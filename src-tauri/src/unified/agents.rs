use super::Agent;
use std::env;
use std::path::{Path, PathBuf};

pub struct Locations {
    pub instructions: PathBuf,
    pub skills: PathBuf,
    pub commands: Option<PathBuf>,
    pub prompts: Option<PathBuf>,
}

fn home_override(key: &str, default: PathBuf) -> PathBuf {
    env::var_os(key)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or(default)
}

pub fn locations(agent: Agent, home: &Path, project: Option<&Path>) -> Locations {
    let (config, instructions, skills, commands, prompts) = match (agent, project) {
        (Agent::OpenCode, Some(root)) => (
            root.join(".opencode"),
            root.join("AGENTS.md"),
            None,
            true,
            None,
        ),
        (Agent::Qoder, Some(root)) => (
            root.join(".qoder"),
            root.join("AGENTS.md"),
            None,
            true,
            None,
        ),
        (Agent::ClaudeCode, Some(root)) => (
            root.join(".claude"),
            root.join("AGENTS.md"),
            None,
            true,
            None,
        ),
        (Agent::Codex, Some(root)) => (
            root.join(".agents"),
            root.join("AGENTS.md"),
            None,
            false,
            None,
        ),
        (Agent::GithubCopilot, Some(root)) => (
            root.join(".github"),
            root.join("AGENTS.md"),
            None,
            false,
            Some(root.join(".github/prompts")),
        ),
        (Agent::OpenCode, None) => {
            let root = home_override("XDG_CONFIG_HOME", home.join(".config")).join("opencode");
            (root.clone(), root.join("AGENTS.md"), None, true, None)
        }
        (Agent::Qoder, None) => {
            let root = home_override("QODER_CONFIG_DIR", home.join(".qoder"));
            (root.clone(), root.join("AGENTS.md"), None, true, None)
        }
        (Agent::ClaudeCode, None) => {
            let root = home_override("CLAUDE_CONFIG_DIR", home.join(".claude"));
            (root.clone(), root.join("CLAUDE.md"), None, true, None)
        }
        (Agent::Codex, None) => {
            let root = home_override("CODEX_HOME", home.join(".codex"));
            (
                root.clone(),
                root.join("AGENTS.md"),
                Some(home.join(".agents/skills")),
                false,
                None,
            )
        }
        (Agent::GithubCopilot, None) => {
            let root = home.join(".copilot");
            (
                root.clone(),
                root.join("copilot-instructions.md"),
                None,
                false,
                None,
            )
        }
    };
    Locations {
        instructions,
        skills: skills.unwrap_or_else(|| config.join("skills")),
        commands: commands.then(|| config.join("commands")),
        prompts,
    }
}
