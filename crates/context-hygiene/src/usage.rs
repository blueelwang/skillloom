use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use chrono::{DateTime, TimeZone, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use skillloom_agent_registry::{AgentId, AgentRegistry};
use skillloom_ssot_engine::SkillName;
use skillloom_ssot_engine::manifest::atomic_write;

const USAGE_CACHE_VERSION: u32 = 1;

/// Aggregated usage summary for a single skill across native agent logs & session transcripts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillUsageSummary {
    pub total_uses: u64,
    pub last_used_at: Option<DateTime<Utc>>,
    pub sources: Vec<AgentId>,
    /// Per-agent usage count breakdown (e.g. `{"antigravity": 6, "claude": 3, "qoder": 5}`).
    #[serde(default)]
    pub by_agent: BTreeMap<AgentId, u64>,
}

#[derive(Debug, Deserialize)]
struct QoderUsageEntry {
    #[serde(rename = "usageCount", default)]
    usage_count: u64,
    #[serde(rename = "lastUsedAt", default)]
    last_used_at: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct UsageCache {
    #[serde(default = "default_cache_version")]
    version: u32,
    #[serde(default)]
    files: BTreeMap<String, CachedTranscriptFile>,
}

fn default_cache_version() -> u32 {
    USAGE_CACHE_VERSION
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CachedTranscriptFile {
    mtime_secs: u64,
    file_len: u64,
    /// Per-session deduplicated hits: `(skill_name, timestamp_ms)`.
    hits: Vec<(String, Option<i64>)>,
}

#[derive(Debug, Clone, Copy)]
enum TranscriptFormat {
    Claude,
    Antigravity,
    GenericJsonl,
}

/// Best-effort read-only collector of native agent usage logs (Strategy 1)
/// and incremental session transcript logs (Strategy 2).
pub fn collect_agent_usage(registry: &AgentRegistry) -> BTreeMap<SkillName, SkillUsageSummary> {
    let mut map: BTreeMap<SkillName, SkillUsageSummary> = BTreeMap::new();
    let cache_path = registry.config_dir().join("usage-cache.json");
    let mut cache = load_usage_cache(&cache_path);
    let mut cache_dirty = false;

    // Strategy 1: Native usage files
    if let Some(qoder) = registry.get("qoder") {
        let path = qoder.home_dir.join("skill-usage.json");
        parse_qoder_usage(&path, &qoder.id, &mut map);
    }

    // Strategy 2: Session transcript logs (with per-file mtime+size incremental cache)
    if let Some(claude) = registry.get("claude") {
        let projects_dir = claude.home_dir.join("projects");
        let files = collect_jsonl_files(&projects_dir, 3);
        scan_transcript_files(
            &files,
            &claude.id,
            TranscriptFormat::Claude,
            &mut cache,
            &mut cache_dirty,
            &mut map,
        );
    }

    if let Some(agy) = registry.get("antigravity") {
        let mut roots = vec![agy.home_dir.clone()];
        roots.extend(agy.probe_dirs.iter().cloned());
        let mut files = Vec::new();
        for root in roots {
            collect_antigravity_transcripts(&root.join("brain"), &mut files);
        }
        scan_transcript_files(
            &files,
            &agy.id,
            TranscriptFormat::Antigravity,
            &mut cache,
            &mut cache_dirty,
            &mut map,
        );
    }

    if let Some(codex) = registry.get("codex") {
        let sessions_dir = codex.home_dir.join("sessions");
        let files = collect_jsonl_files(&sessions_dir, 5);
        scan_transcript_files(
            &files,
            &codex.id,
            TranscriptFormat::GenericJsonl,
            &mut cache,
            &mut cache_dirty,
            &mut map,
        );

        // Fallback to Codex mention_usage.json for skills not already counted in session logs.
        let path = codex.home_dir.join("mention_usage.json");
        parse_codex_mentions(&path, &codex.id, &mut map);
    }

    if let Some(pi) = registry.get("pi") {
        let sessions_dir = pi.home_dir.join("sessions");
        let files = collect_jsonl_files(&sessions_dir, 5);
        scan_transcript_files(
            &files,
            &pi.id,
            TranscriptFormat::GenericJsonl,
            &mut cache,
            &mut cache_dirty,
            &mut map,
        );
    }

    if cache_dirty {
        save_usage_cache(&cache_path, &cache);
    }

    map
}

fn load_usage_cache(path: &Path) -> UsageCache {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return UsageCache {
            version: USAGE_CACHE_VERSION,
            files: BTreeMap::new(),
        };
    };
    let Ok(parsed) = serde_json::from_str::<UsageCache>(&raw) else {
        return UsageCache {
            version: USAGE_CACHE_VERSION,
            files: BTreeMap::new(),
        };
    };
    if parsed.version != USAGE_CACHE_VERSION {
        return UsageCache {
            version: USAGE_CACHE_VERSION,
            files: BTreeMap::new(),
        };
    }
    parsed
}

fn save_usage_cache(path: &Path, cache: &UsageCache) {
    if let Ok(json) = serde_json::to_string(cache) {
        let _ = atomic_write(path, json.as_bytes());
    }
}

fn file_signature(path: &Path) -> Option<(u64, u64, Option<DateTime<Utc>>)> {
    let meta = std::fs::metadata(path).ok()?;
    let modified = meta.modified().ok();
    let mtime_secs = modified
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mtime_dt = modified.map(DateTime::<Utc>::from);
    Some((mtime_secs, meta.len(), mtime_dt))
}

fn collect_jsonl_files(dir: &Path, max_depth: usize) -> Vec<PathBuf> {
    let mut out = Vec::new();
    collect_jsonl_recursive(dir, max_depth, &mut out);
    out.sort();
    out
}

fn collect_jsonl_recursive(dir: &Path, depth_left: usize, out: &mut Vec<PathBuf>) {
    if !dir.is_dir() {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_symlink() {
            continue;
        }
        if ft.is_dir() {
            if depth_left > 0 {
                collect_jsonl_recursive(&path, depth_left - 1, out);
            }
        } else if ft.is_file() && path.extension().is_some_and(|e| e == "jsonl") {
            out.push(path);
        }
    }
}

fn collect_antigravity_transcripts(brain_dir: &Path, out: &mut Vec<PathBuf>) {
    if !brain_dir.is_dir() {
        return;
    }
    let Ok(entries) = std::fs::read_dir(brain_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let candidate = entry
            .path()
            .join(".system_generated")
            .join("logs")
            .join("transcript.jsonl");
        if candidate.is_file() {
            out.push(candidate);
        }
    }
}

fn scan_transcript_files(
    files: &[PathBuf],
    agent_id: &AgentId,
    format: TranscriptFormat,
    cache: &mut UsageCache,
    cache_dirty: &mut bool,
    out: &mut BTreeMap<SkillName, SkillUsageSummary>,
) {
    for path in files {
        let Some((mtime_secs, file_len, mtime_dt)) = file_signature(path) else {
            continue;
        };
        let key = path.to_string_lossy().to_string();

        let hits = if let Some(cached) = cache.files.get(&key)
            && cached.mtime_secs == mtime_secs
            && cached.file_len == file_len
        {
            cached.hits.clone()
        } else {
            let parsed = parse_single_transcript(path, format, mtime_dt);
            cache.files.insert(
                key,
                CachedTranscriptFile {
                    mtime_secs,
                    file_len,
                    hits: parsed.clone(),
                },
            );
            *cache_dirty = true;
            parsed
        };

        for (raw_skill, ts_ms) in hits {
            let Ok(skill) = SkillName::new(raw_skill) else {
                continue;
            };
            let ts = ts_ms.and_then(|ms| Utc.timestamp_millis_opt(ms).single());
            merge_usage(out, skill, agent_id, 1, ts);
        }
    }
}

/// Parse one session transcript file, returning deduplicated `(skill_name, latest_ts_ms)` pairs.
fn parse_single_transcript(
    path: &Path,
    format: TranscriptFormat,
    fallback_mtime: Option<DateTime<Utc>>,
) -> Vec<(String, Option<i64>)> {
    let Ok(file) = File::open(path) else {
        return Vec::new();
    };
    let reader = BufReader::new(file);
    let fallback_ms = fallback_mtime.map(|dt| dt.timestamp_millis());
    let mut session_hits: BTreeMap<String, Option<i64>> = BTreeMap::new();

    for line_res in reader.lines() {
        let Ok(line) = line_res else {
            continue;
        };
        // Fast zero-JSON-parse pre-filter: skip lines that cannot reference a skill invocation.
        if !line.contains("SKILL.md") && !line.contains("\"Skill\"") {
            continue;
        }
        match format {
            TranscriptFormat::Claude => {
                extract_claude_line(&line, fallback_ms, &mut session_hits);
            }
            TranscriptFormat::Antigravity => {
                extract_antigravity_line(&line, fallback_ms, &mut session_hits);
            }
            TranscriptFormat::GenericJsonl => {
                extract_generic_jsonl_line(&line, fallback_ms, &mut session_hits);
            }
        }
    }

    session_hits.into_iter().collect()
}

fn record_session_hit(
    session_hits: &mut BTreeMap<String, Option<i64>>,
    skill: SkillName,
    ts_ms: Option<i64>,
) {
    let entry = session_hits
        .entry(skill.as_str().to_string())
        .or_insert(None);
    *entry = match (*entry, ts_ms) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (None, Some(b)) => Some(b),
        (Some(a), None) => Some(a),
        (None, None) => None,
    };
}

fn parse_rfc3339_ms(raw: Option<&str>) -> Option<i64> {
    let s = raw?;
    DateTime::parse_from_rfc3339(s)
        .ok()
        .map(|dt| dt.timestamp_millis())
}

/// Extract a validated `SkillName` from a path pointing to `.../<skill>/SKILL.md`.
fn extract_skill_from_skill_md_path(raw: &str) -> Option<SkillName> {
    let cleaned = raw.trim().trim_matches('"').trim_matches('\'');
    let p = Path::new(cleaned);
    if !p.file_name().is_some_and(|f| f == "SKILL.md") {
        return None;
    }
    let parent = p.parent()?;
    let skill_folder = parent.file_name()?.to_string_lossy().to_string();
    SkillName::new(skill_folder).ok()
}

fn extract_claude_line(
    line: &str,
    fallback_ms: Option<i64>,
    session_hits: &mut BTreeMap<String, Option<i64>>,
) {
    let Ok(val) = serde_json::from_str::<Value>(line) else {
        return;
    };
    let ts_ms = parse_rfc3339_ms(val.get("timestamp").and_then(Value::as_str)).or(fallback_ms);
    let Some(blocks) = val
        .get("message")
        .and_then(|m| m.get("content"))
        .and_then(Value::as_array)
    else {
        return;
    };

    for block in blocks {
        if block.get("type").and_then(Value::as_str) != Some("tool_use") {
            continue;
        }
        let tool_name = block.get("name").and_then(Value::as_str).unwrap_or("");
        let Some(input) = block.get("input").and_then(Value::as_object) else {
            continue;
        };

        if tool_name == "Skill" {
            let raw_skill = input
                .get("skill")
                .or_else(|| input.get("name"))
                .and_then(Value::as_str);
            if let Some(s) = raw_skill {
                let normalized = s.trim().trim_start_matches('/');
                // Handle optional `namespace:skill` format by taking the trailing segment if needed
                let candidate = normalized.rsplit(':').next().unwrap_or(normalized);
                if let Ok(skill) = SkillName::new(candidate) {
                    record_session_hit(session_hits, skill, ts_ms);
                }
            }
        } else {
            for key in ["file_path", "path", "Path"] {
                if let Some(p) = input.get(key).and_then(Value::as_str)
                    && let Some(skill) = extract_skill_from_skill_md_path(p)
                {
                    record_session_hit(session_hits, skill, ts_ms);
                }
            }
        }
    }
}

fn extract_antigravity_line(
    line: &str,
    fallback_ms: Option<i64>,
    session_hits: &mut BTreeMap<String, Option<i64>>,
) {
    if !line.contains("tool_calls") {
        return;
    }
    let Ok(val) = serde_json::from_str::<Value>(line) else {
        return;
    };
    let ts_ms = parse_rfc3339_ms(
        val.get("created_at")
            .or_else(|| val.get("timestamp"))
            .and_then(Value::as_str),
    )
    .or(fallback_ms);

    let Some(tool_calls) = val.get("tool_calls").and_then(Value::as_array) else {
        return;
    };
    for tc in tool_calls {
        let name = tc.get("name").and_then(Value::as_str).unwrap_or("");
        if name != "read_file" && name != "view_file" {
            continue;
        }
        let args = tc
            .get("args")
            .or_else(|| tc.get("arguments"))
            .and_then(Value::as_object);
        let Some(args) = args else {
            continue;
        };
        for key in ["Path", "path", "AbsolutePath", "file_path"] {
            if let Some(raw_p) = args.get(key).and_then(Value::as_str)
                && let Some(skill) = extract_skill_from_skill_md_path(raw_p)
            {
                record_session_hit(session_hits, skill, ts_ms);
            }
        }
    }
}

fn extract_generic_jsonl_line(
    line: &str,
    fallback_ms: Option<i64>,
    session_hits: &mut BTreeMap<String, Option<i64>>,
) {
    let ts_ms = serde_json::from_str::<Value>(line)
        .ok()
        .and_then(|v| {
            parse_rfc3339_ms(
                v.get("timestamp")
                    .or_else(|| v.get("created_at"))
                    .and_then(Value::as_str),
            )
        })
        .or(fallback_ms);

    // Scan for `.../<skill>/SKILL.md` substrings inside tool payloads.
    let mut rest = line;
    while let Some(idx) = rest.find("SKILL.md") {
        let prefix = &rest[..idx];
        // Walk backwards to find the start of the path token (quote, space, or delimiter).
        let token_start = prefix
            .rfind(['"', '\'', ' ', '\t', '\\', '\n'])
            .map(|i| i + 1)
            .unwrap_or(0);
        let candidate_path = format!("{}SKILL.md", &prefix[token_start..]);
        if candidate_path.contains("/skills/")
            && let Some(skill) = extract_skill_from_skill_md_path(&candidate_path)
        {
            record_session_hit(session_hits, skill, ts_ms);
        }
        rest = &rest[idx + "SKILL.md".len()..];
    }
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
        // Avoid double-counting if Codex session logs already captured uses for this skill.
        let already_counted_for_codex = out
            .get(&skill)
            .is_some_and(|s| s.by_agent.contains_key(agent_id));
        if !already_counted_for_codex {
            merge_usage(out, skill, agent_id, 1, file_mtime);
        }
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
    *entry.by_agent.entry(agent_id.clone()).or_insert(0) += uses;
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

    #[test]
    fn parses_claude_antigravity_and_codex_transcripts_with_dedup_and_cache() {
        let tmp = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
        let home = tmp.path();

        // 1. Claude Code session with Skill tool + duplicate paginated Read of same SKILL.md
        let claude_proj = home.join(".claude/projects/demo-proj");
        std::fs::create_dir_all(&claude_proj).unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(
            claude_proj.join("sess-1.jsonl"),
            concat!(
                r#"{"timestamp":"2026-12-10T10:00:00Z","message":{"content":[{"type":"tool_use","name":"Skill","input":{"skill":"grill-me"}}]}}"#,
                "\n",
                r#"{"timestamp":"2026-12-10T10:05:00Z","message":{"content":[{"type":"tool_use","name":"Read","input":{"file_path":"/Users/demo/.claude/skills/grill-me/SKILL.md"}}]}}"#,
                "\n",
                r#"{"timestamp":"2026-12-10T10:06:00Z","message":{"content":[{"type":"tool_use","name":"Read","input":{"file_path":"/Users/demo/.claude/skills/tdd/SKILL.md"}}]}}"#,
                "\n"
            ),
        )
        .unwrap_or_else(|e| panic!("{e}"));

        // 2. Antigravity CLI probe_dir transcript (note double-quoted args.Path!)
        let agy_logs = home.join(".gemini/antigravity-cli/brain/conv-1/.system_generated/logs");
        std::fs::create_dir_all(&agy_logs).unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(
            agy_logs.join("transcript.jsonl"),
            r#"{"created_at":"2026-12-15T08:00:00Z","tool_calls":[{"name":"read_file","args":{"Path":"\"/Users/demo/.agents/skills/grill-me/SKILL.md\""}}]}"#,
        )
        .unwrap_or_else(|e| panic!("{e}"));

        // 3. Codex session log
        let codex_sess = home.join(".codex/sessions/2026/12/16");
        std::fs::create_dir_all(&codex_sess).unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(
            codex_sess.join("rollout-1.jsonl"),
            r#"{"timestamp":"2026-12-16T09:00:00Z","payload":{"path":"/Users/demo/.codex/skills/tdd/SKILL.md"}}"#,
        )
        .unwrap_or_else(|e| panic!("{e}"));

        let env = MockEnv::with_home(home);
        let reg = AgentRegistry::load(&env, None).unwrap_or_else(|e| panic!("{e}"));
        let usage = collect_agent_usage(&reg);

        // grill-me: 1 from claude (deduplicated within sess-1) + 1 from antigravity = 2
        let grill = usage
            .get(&SkillName::new("grill-me").unwrap_or_else(|e| panic!("{e}")))
            .unwrap_or_else(|| panic!("grill-me missing"));
        assert_eq!(grill.total_uses, 2);
        assert_eq!(
            grill
                .by_agent
                .get(&AgentId::new("claude").unwrap_or_else(|e| panic!("{e}"))),
            Some(&1)
        );
        assert_eq!(
            grill
                .by_agent
                .get(&AgentId::new("antigravity").unwrap_or_else(|e| panic!("{e}"))),
            Some(&1)
        );

        // tdd: 1 from claude + 1 from codex = 2
        let tdd = usage
            .get(&SkillName::new("tdd").unwrap_or_else(|e| panic!("{e}")))
            .unwrap_or_else(|| panic!("tdd missing"));
        assert_eq!(tdd.total_uses, 2);

        // Cache file must have been written and second call must return identical result
        assert!(reg.config_dir().join("usage-cache.json").is_file());
        let cached_usage = collect_agent_usage(&reg);
        assert_eq!(cached_usage, usage);
    }
}
