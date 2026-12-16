use std::collections::BTreeMap;
use std::path::Path;

use chrono::{DateTime, TimeZone, Utc};
use serde::{Deserialize, Serialize};
use skillloom_agent_registry::{AgentId, AgentRegistry};
use skillloom_ssot_engine::SkillName;

/// Aggregated usage summary for a single skill across native agent logs.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillUsageSummary {
    pub total_uses: u64,
    pub last_used_at: Option<DateTime<Utc>>,
    pub sources: Vec<AgentId>,
}

#[derive(Debug, Deserialize)]
struct QoderUsageEntry {
    #[serde(rename = "usageCount", default)]
    usage_count: u64,
    #[serde(rename = "lastUsedAt", default)]
    last_used_at: Option<i64>,
}

/// Best-effort read-only collector of native agent skill usage logs (Qoder, Codex, etc.).
pub fn collect_agent_usage(registry: &AgentRegistry) -> BTreeMap<SkillName, SkillUsageSummary> {
    let mut map: BTreeMap<SkillName, SkillUsageSummary> = BTreeMap::new();

    if let Some(qoder) = registry.get("qoder") {
        let path = qoder.home_dir.join("skill-usage.json");
        parse_qoder_usage(&path, &qoder.id, &mut map);
    }

    if let Some(codex) = registry.get("codex") {
        let path = codex.home_dir.join("mention_usage.json");
        parse_codex_mentions(&path, &codex.id, &mut map);
    }

    map
}

fn parse_qoder_usage(
    path: &Path,
    agent_id: &AgentId,
    out: &mut BTreeMap<SkillName, SkillUsageSummary>,
) {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return;
    };
    let Ok(entries) = serde_json::from_str::<BTreeMap<String, QoderUsageEntry>>(&raw) else {
        return;
    };

    for (raw_name, item) in entries {
        let Ok(skill) = SkillName::new(raw_name) else {
            continue;
        };
        let last_used = item
            .last_used_at
            .and_then(|ms| Utc.timestamp_millis_opt(ms).single());
        merge_usage(out, skill, agent_id, item.usage_count, last_used);
    }
}

fn parse_codex_mentions(
    path: &Path,
    agent_id: &AgentId,
    out: &mut BTreeMap<SkillName, SkillUsageSummary>,
) {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return;
    };
    let Ok(paths) = serde_json::from_str::<Vec<String>>(&raw) else {
        return;
    };

    let file_mtime = std::fs::metadata(path)
        .ok()
        .and_then(|m| m.modified().ok())
        .map(DateTime::<Utc>::from);

    for p_str in paths {
        let p = Path::new(&p_str);
        // Expected shape: `.../skills/<skill-name>/SKILL.md`
        let folder_name = if p.file_name().is_some_and(|f| f == "SKILL.md") {
            p.parent().and_then(|d| d.file_name())
        } else {
            p.file_name()
        };
        let Some(name_str) = folder_name.map(|n| n.to_string_lossy().to_string()) else {
            continue;
        };
        let Ok(skill) = SkillName::new(name_str) else {
            continue;
        };
        merge_usage(out, skill, agent_id, 1, file_mtime);
    }
}

fn merge_usage(
    out: &mut BTreeMap<SkillName, SkillUsageSummary>,
    skill: SkillName,
    agent_id: &AgentId,
    uses: u64,
    last_used: Option<DateTime<Utc>>,
) {
    let entry = out.entry(skill).or_default();
    entry.total_uses = entry.total_uses.saturating_add(uses);
    if !entry.sources.contains(agent_id) {
        entry.sources.push(agent_id.clone());
    }
    entry.last_used_at = match (entry.last_used_at, last_used) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (None, Some(b)) => Some(b),
        (Some(a), None) => Some(a),
        (None, None) => None,
    };
}

#[cfg(test)]
mod tests {
    use skillloom_agent_registry::MockEnv;
    use tempfile::TempDir;

    use super::*;

    #[test]
    fn parses_real_qoder_and_codex_usage_formats() {
        let tmp = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
        let home = tmp.path();

        std::fs::create_dir_all(home.join(".qoder")).unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(
            home.join(".qoder/skill-usage.json"),
            r#"{"git-workflow":{"usageCount":5,"lastUsedAt":1796713211440},"bad:plugin":{"usageCount":2,"lastUsedAt":1796713211440}}"#,
        )
        .unwrap_or_else(|e| panic!("{e}"));

        std::fs::create_dir_all(home.join(".codex")).unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(
            home.join(".codex/mention_usage.json"),
            r#"["/Users/demo/.codex/skills/mysql-table-standard/SKILL.md"]"#,
        )
        .unwrap_or_else(|e| panic!("{e}"));

        let env = MockEnv::with_home(home);
        let reg = AgentRegistry::load(&env, None).unwrap_or_else(|e| panic!("{e}"));
        let usage = collect_agent_usage(&reg);

        let git = usage
            .get(&SkillName::new("git-workflow").unwrap_or_else(|e| panic!("{e}")))
            .unwrap_or_else(|| panic!("git-workflow usage missing"));
        assert_eq!(git.total_uses, 5);
        assert!(git.last_used_at.is_some());
        assert_eq!(git.sources.len(), 1);

        let mysql = usage
            .get(&SkillName::new("mysql-table-standard").unwrap_or_else(|e| panic!("{e}")))
            .unwrap_or_else(|| panic!("mysql usage missing"));
        assert_eq!(mysql.total_uses, 1);
        assert!(mysql.last_used_at.is_some());
    }
}
