use std::process::Command;

use serde::{Deserialize, Serialize};

use crate::error::LifecycleError;

const SKILLS_SH_SEARCH_URL: &str = "https://skills.sh/api/search";
const DEFAULT_LIMIT: usize = 10;
const MAX_LIMIT: usize = 50;

/// A skill result returned by the `skills.sh` remote directory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegistrySkillHit {
    pub id: String,
    pub source: String,
    pub skill_id: String,
    pub name: String,
    pub installs: u64,
    /// Ready-to-install specifier (`<source>@<skill_id>`).
    pub install_spec: String,
}

#[derive(Debug, Deserialize)]
struct RawSearchResponse {
    #[serde(default)]
    skills: Vec<RawSkillHit>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawSkillHit {
    #[serde(default)]
    id: String,
    #[serde(default)]
    source: String,
    #[serde(default)]
    skill_id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    installs: u64,
}

/// Parse the raw JSON payload from `https://skills.sh/api/search`.
pub fn parse_search_response(raw_json: &str) -> Result<Vec<RegistrySkillHit>, LifecycleError> {
    let parsed: RawSearchResponse = serde_json::from_str(raw_json)
        .map_err(|e| LifecycleError::SearchFailed(format!("invalid registry JSON: {e}")))?;

    let mut out = Vec::with_capacity(parsed.skills.len());
    for item in parsed.skills {
        if item.source.trim().is_empty() || item.skill_id.trim().is_empty() {
            continue;
        }
        let name = if item.name.trim().is_empty() {
            item.skill_id.clone()
        } else {
            item.name
        };
        let install_spec = format!("{}@{}", item.source, item.skill_id);
        out.push(RegistrySkillHit {
            id: item.id,
            source: item.source,
            skill_id: item.skill_id,
            name,
            installs: item.installs,
            install_spec,
        });
    }
    Ok(out)
}

/// Query the public `skills.sh` directory for skills matching `query`.
pub fn search_skills_sh(
    query: &str,
    limit: usize,
) -> Result<Vec<RegistrySkillHit>, LifecycleError> {
    let q = query.trim();
    if q.is_empty() {
        return Ok(Vec::new());
    }
    let effective_limit = if limit == 0 {
        DEFAULT_LIMIT
    } else {
        limit.min(MAX_LIMIT)
    };

    let output = Command::new("curl")
        .args([
            "-sSfL",
            "--max-time",
            "8",
            "--get",
            "--data-urlencode",
            &format!("q={q}"),
            "--data-urlencode",
            &format!("limit={effective_limit}"),
            SKILLS_SH_SEARCH_URL,
        ])
        .output()
        .map_err(|e| LifecycleError::SearchFailed(format!("failed to run curl: {e}")))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(LifecycleError::SearchFailed(if stderr.is_empty() {
            format!("curl exited with status {}", output.status)
        } else {
            stderr
        }));
    }

    let body = String::from_utf8_lossy(&output.stdout);
    parse_search_response(&body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_skills_sh_search_json_and_builds_install_spec() {
        let raw = r#"{
            "query": "grill-me",
            "skills": [
                {
                    "id": "mattpocock/skills/grill-me",
                    "source": "mattpocock/skills",
                    "skillId": "grill-me",
                    "name": "grill-me",
                    "installs": 1733823
                },
                {
                    "id": "invalid-missing-source",
                    "source": "",
                    "skillId": "foo",
                    "name": "foo",
                    "installs": 1
                }
            ]
        }"#;
        let hits = parse_search_response(raw).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].source, "mattpocock/skills");
        assert_eq!(hits[0].skill_id, "grill-me");
        assert_eq!(hits[0].install_spec, "mattpocock/skills@grill-me");
        assert_eq!(hits[0].installs, 1_733_823);
    }

    #[test]
    fn empty_query_returns_empty_without_network() {
        let hits = search_skills_sh("   ", 10).unwrap_or_else(|e| panic!("{e}"));
        assert!(hits.is_empty());
    }
}
