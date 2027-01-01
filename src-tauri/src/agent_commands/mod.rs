mod opencode;
mod qoder;

use crate::error::{AppError, display_error};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CommandAgent {
    OpenCode,
    Qoder,
}

impl CommandAgent {
    pub const ALL: [Self; 2] = [Self::OpenCode, Self::Qoder];

    pub fn id(self) -> &'static str {
        match self {
            Self::OpenCode => "opencode",
            Self::Qoder => "qoder",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::OpenCode => "OpenCode",
            Self::Qoder => "Qoder",
        }
    }

    pub fn source_directory(self, repository: &Path) -> PathBuf {
        repository.join("commands").join(self.id())
    }

    pub fn destination(self, home: &Path, xdg: Option<&Path>) -> PathBuf {
        match self {
            Self::OpenCode => xdg
                .map(Path::to_path_buf)
                .unwrap_or_else(|| home.join(".config"))
                .join("opencode/commands"),
            Self::Qoder => home.join(".qoder/commands"),
        }
    }

    pub fn scan(self, repository: &Path) -> Result<Vec<AgentCommand>, AppError> {
        match self {
            Self::OpenCode => opencode::scan(repository),
            Self::Qoder => qoder::scan(repository),
        }
    }

    pub(crate) fn validate_content(self, path: &Path, content: &str) -> Result<(), AppError> {
        match self {
            Self::OpenCode => opencode::parse_command(content).map(|_| ()),
            Self::Qoder => qoder::parse_command(content).map(|_| ()),
        }
        .map_err(|detail| self.invalid(path, &detail))
    }

    fn invalid(self, path: &Path, detail: &str) -> AppError {
        let detail = format!("{}: {detail}", path.display());
        match self {
            Self::OpenCode => AppError::OpenCodeCommandsInvalid { detail },
            Self::Qoder => AppError::QoderCommandsInvalid { detail },
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentCommand {
    pub name: String,
    pub source_path: PathBuf,
    pub description: Option<String>,
}

fn source_root(agent: CommandAgent, repository: &Path) -> Result<Option<PathBuf>, AppError> {
    let root = agent.source_directory(repository);
    // Check both components so a linked commands/ parent cannot escape the library.
    for path in [repository.join("commands"), root.clone()] {
        match fs::symlink_metadata(&path) {
            Ok(metadata) if crate::links::is_real_directory(&metadata) => {}
            Ok(_) => {
                return Err(
                    agent.invalid(&path, "Use a real directory, not a file or symbolic link.")
                );
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(agent.invalid(&path, &display_error(error))),
        }
    }
    Ok(Some(root))
}

struct Frontmatter {
    yaml: String,
    fields: BTreeMap<String, serde_saphyr::Spanned<serde_json::Value>>,
}

// Both agents use YAML-delimited Markdown. Validate the envelope before applying
// the individual agent's field and invocation-name rules.
fn parse_frontmatter(content: &str) -> Result<Option<Frontmatter>, String> {
    let content = content.trim_start_matches('\u{feff}');
    let mut lines = content.lines();
    if lines.next().map(str::trim_end) != Some("---") {
        if content.starts_with("---") && !content.starts_with("----") {
            return Err("Use a plain --- line to open YAML frontmatter; language-tagged headers are not supported.".into());
        }
        return if content.trim().is_empty() {
            Err("The command prompt must not be empty.".into())
        } else {
            Ok(None)
        };
    }
    let mut yaml = String::new();
    let mut closed = false;
    for line in lines.by_ref() {
        if line.trim_end() == "---" {
            closed = true;
            break;
        }
        yaml.push_str(line);
        yaml.push('\n');
        if yaml.len() > 64 * 1024 {
            return Err("Command frontmatter must not exceed 64 KiB.".into());
        }
    }
    if !closed {
        return Err("The YAML frontmatter is missing its closing delimiter.".into());
    }
    let fields = if yaml.trim().is_empty() {
        BTreeMap::new()
    } else {
        let options = serde_saphyr::options! { no_schema: true, strict_booleans: true };
        serde_saphyr::from_str_with_options(&yaml, options)
            .map_err(|_| "Use a valid YAML mapping without duplicate keys.".to_owned())?
    };
    if lines.all(|line| line.trim().is_empty()) {
        return Err("The command prompt must not be empty.".into());
    }
    Ok(Some(Frontmatter { yaml, fields }))
}

// Spans point at a quote for quoted scalars, but at the first content line for
// block scalars. Follow aliases to their definition before inspecting the style.
fn explicit_string(yaml: &str, value: &serde_saphyr::Spanned<serde_json::Value>) -> bool {
    let line_number = value.defined.line().saturating_sub(1) as usize;
    let column = value.defined.column().saturating_sub(1) as usize;
    let Some(line) = yaml.lines().nth(line_number) else {
        return false;
    };
    if matches!(line.chars().nth(column), Some('\'' | '"')) {
        return true;
    }
    line.chars().take(column).all(char::is_whitespace)
        && yaml
            .lines()
            .take(line_number)
            .filter(|line| !line.trim().is_empty())
            .last()
            .and_then(|line| line.split_once(':'))
            .is_some_and(|(_, value)| value.trim_start().starts_with(['|', '>']))
}

// gray-matter/js-yaml (used by OpenCode v1 and v2) resolves YAML 1.1 dates
// and sexagesimal numbers that serde's JSON value model represents as strings.
fn ambiguous_yaml_string(text: &str) -> bool {
    let bytes = text.as_bytes();
    let date = bytes.len() >= 8
        && bytes[..4].iter().all(u8::is_ascii_digit)
        && bytes[4] == b'-'
        && text[5..].split('-').next().is_some_and(|part| {
            !part.is_empty() && part.len() <= 2 && part.bytes().all(|byte| byte.is_ascii_digit())
        })
        && text[5..].contains('-');
    let numeric = text.strip_prefix(['+', '-']).unwrap_or(text);
    let parts = numeric.split(':').collect::<Vec<_>>();
    let base60 = parts.len() > 1
        && parts.iter().all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || byte == b'_' || byte == b'.')
        });
    date || base60
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_destinations_distinguish_xdg_from_qoder_home() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        let xdg = home.join("xdg");
        assert_eq!(
            CommandAgent::OpenCode.destination(home, Some(&xdg)),
            xdg.join("opencode/commands")
        );
        assert_eq!(
            CommandAgent::OpenCode.destination(home, None),
            home.join(".config/opencode/commands")
        );
        assert_eq!(
            CommandAgent::Qoder.destination(home, Some(&xdg)),
            home.join(".qoder/commands")
        );
    }
}
