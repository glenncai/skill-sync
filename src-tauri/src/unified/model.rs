use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Agent {
    #[serde(rename = "opencode")]
    OpenCode,
    Qoder,
    ClaudeCode,
    Codex,
    GithubCopilot,
}

impl Agent {
    pub const ALL: [Self; 5] = [
        Self::OpenCode,
        Self::Qoder,
        Self::ClaudeCode,
        Self::Codex,
        Self::GithubCopilot,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::OpenCode => "opencode",
            Self::Qoder => "qoder",
            Self::ClaudeCode => "claude-code",
            Self::Codex => "codex",
            Self::GithubCopilot => "copilot",
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectBinding {
    pub id: String,
    pub project_id: String,
    pub root: PathBuf,
    pub agents: Vec<Agent>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Ownership {
    File { checksum: String, created: bool },
    Link { source: PathBuf },
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ManagedEntry {
    pub scope: String,
    pub destination: PathBuf,
    pub ownership: Ownership,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncInput {
    pub binding_id: Option<String>,
    pub agents: Vec<Agent>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportInput {
    pub binding_id: Option<String>,
    pub agent: Agent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Create,
    Update,
    Adopt,
    Keep,
    Remove,
    Preserve,
    Conflict,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanRow {
    pub resource: String,
    pub destination: PathBuf,
    pub action: Action,
    pub detail: String,
    pub checksum: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanView {
    pub token: String,
    pub rows: Vec<PlanRow>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnifiedView {
    pub global_agents: Vec<Agent>,
    pub projects: Vec<ProjectBinding>,
    pub profiles: Vec<String>,
    pub managed_count: usize,
}
