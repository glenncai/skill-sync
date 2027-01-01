use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomSkillTarget {
    pub id: String,
    pub label: String,
    pub root: PathBuf,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillTarget {
    pub id: String,
    pub label: String,
    pub root: PathBuf,
    pub hint: String,
    pub custom: bool,
    pub can_link: bool,
}
