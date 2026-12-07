//! The tokens a transcript used, summed from the `message.usage` of its
//! assistant entries. A file is read once: each read starts where the last
//! one stopped.

use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

/// The tokens of one or more API calls. It reads the `usage` of a message.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Tokens {
    #[serde(rename = "input_tokens", default)]
    pub input: u64,
    #[serde(rename = "output_tokens", default)]
    pub output: u64,
    #[serde(rename = "cache_read_input_tokens", default)]
    pub cache_read: u64,
    #[serde(rename = "cache_creation_input_tokens", default)]
    pub cache_write: u64,
}

impl Tokens {
    pub fn total(self) -> u64 {
        self.input + self.output + self.cache_read + self.cache_write
    }

    fn add(&mut self, other: Tokens) {
        self.input += other.input;
        self.output += other.output;
        self.cache_read += other.cache_read;
        self.cache_write += other.cache_write;
    }
}

/// The tokens of a worktree's conversations, by model name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    pub by_model: BTreeMap<String, Tokens>,
}

impl Usage {
    pub fn total(&self) -> u64 {
        self.by_model.values().map(|t| t.total()).sum()
    }

    pub fn add(&mut self, other: &Usage) {
        for (model, tokens) in &other.by_model {
            self.by_model.entry(model.clone()).or_default().add(*tokens);
        }
    }
}

#[derive(Deserialize)]
#[serde(tag = "type")]
enum Entry {
    #[serde(rename = "assistant")]
    Assistant { timestamp: Option<String>, message: Message },
    #[serde(other)]
    Other,
}

#[derive(Deserialize)]
struct Message {
    id: Option<String>,
    model: Option<String>,
    usage: Option<Tokens>,
}

/// What one transcript file used, and how far it was read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Tally {
    /// The byte after the last whole line read. A line that Claude Code is
    /// still writing waits for the next read.
    read_to: u64,
    /// Claude Code writes one entry for each content block of a message,
    /// and each one carries the usage of the whole message. Count each
    /// message once.
    messages: BTreeSet<String>,
    pub usage: Usage,
    /// The time of the first assistant entry.
    pub started_at: Option<jiff::Timestamp>,
}

impl Tally {
    /// Reads the bytes added since the last read. A file shorter than what
    /// was read is a new file: it is read again from the start.
    pub(super) fn update(&mut self, path: &Path) {
        let Ok(mut file) = File::open(path) else { return };
        let Ok(len) = file.metadata().map(|m| m.len()) else { return };
        if len < self.read_to {
            *self = Tally::default();
        }
        if file.seek(SeekFrom::Start(self.read_to)).is_err() {
            return;
        }
        let mut bytes = Vec::new();
        if file.read_to_end(&mut bytes).is_err() {
            return;
        }
        let Some(end) = bytes.iter().rposition(|b| *b == b'\n') else { return };
        self.add_lines(&String::from_utf8_lossy(&bytes[..end]));
        self.read_to += u64::try_from(end).unwrap_or(u64::MAX).saturating_add(1);
    }

    /// Lines that do not parse, and entries with no usage, add nothing.
    pub(super) fn add_lines(&mut self, jsonl: &str) {
        for line in jsonl.lines() {
            let Ok(Entry::Assistant { timestamp, message }) = serde_json::from_str::<Entry>(line) else { continue };
            let (Some(tokens), Some(model)) = (message.usage, message.model) else { continue };
            if let Some(id) = message.id
                && !self.messages.insert(id)
            {
                continue;
            }
            if let Some(at) = timestamp.and_then(|t| t.parse::<jiff::Timestamp>().ok()) {
                self.started_at = Some(self.started_at.map_or(at, |s| s.min(at)));
            }
            if tokens.total() > 0 {
                self.usage.by_model.entry(model).or_default().add(tokens);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two entries of one message (a thinking block, then a tool call), as
    /// Claude Code writes them.
    const ONE_MESSAGE: &str = r#"{"type":"assistant","timestamp":"2026-11-15T22:21:07.453Z","requestId":"req_1","message":{"id":"msg_1","model":"claude-opus-5-5","content":[{"type":"thinking","thinking":""}],"usage":{"input_tokens":2,"cache_creation_input_tokens":46301,"cache_read_input_tokens":0,"output_tokens":656,"output_tokens_details":{"thinking_tokens":52},"server_tool_use":{"web_search_requests":0,"web_fetch_requests":0},"service_tier":"standard","cache_creation":{"ephemeral_1h_input_tokens":46301,"ephemeral_5m_input_tokens":0}}}}
{"type":"assistant","timestamp":"2026-11-15T22:21:10.956Z","requestId":"req_1","message":{"id":"msg_1","model":"claude-opus-5-5","content":[{"type":"tool_use","id":"t","name":"Bash","input":{}}],"usage":{"input_tokens":2,"cache_creation_input_tokens":46301,"cache_read_input_tokens":0,"output_tokens":656,"service_tier":"standard"}}}"#;

    const CACHED: &str = r#"{"type":"assistant","timestamp":"2026-11-15T22:21:12.082Z","message":{"id":"msg_2","model":"claude-opus-5-5","content":[],"usage":{"input_tokens":2,"cache_creation_input_tokens":2592,"cache_read_input_tokens":46301,"output_tokens":110}}}"#;

    fn tally(jsonl: &str) -> Tally {
        let mut t = Tally::default();
        t.add_lines(jsonl);
        t
    }

    #[test]
    fn each_message_counts_once_with_its_cache_tokens() {
        let t = tally(&format!("{ONE_MESSAGE}\n{CACHED}"));
        let opus = t.usage.by_model["claude-opus-5-5"];
        assert_eq!(opus, Tokens { input: 4, output: 766, cache_read: 46_301, cache_write: 48_893 });
        assert_eq!(t.usage.total(), 4 + 766 + 46_301 + 48_893);
        assert_eq!(t.started_at, Some("2026-11-15T22:21:07.453Z".parse().unwrap()));
    }

    #[test]
    fn entries_with_no_usage_and_other_entries_add_nothing() {
        let jsonl = [
            r#"{"type":"user","message":{"content":"Fix it."}}"#,
            r#"{"type":"assistant","message":{"id":"m","model":"claude-opus-5-5","content":[]}}"#,
            r#"{"type":"assistant","message":{"id":"s","model":"<synthetic>","content":[],"usage":{"input_tokens":0,"output_tokens":0}}}"#,
            r#"{"type":"summary","summary":"Title"}"#,
            r#"ntent":[],"usage":{"input_tokens":9}}}"#,
        ]
        .join("\n");
        assert_eq!(tally(&jsonl).usage, Usage::default());
    }

    #[test]
    fn each_model_keeps_its_own_tokens() {
        let sonnet = r#"{"type":"assistant","isSidechain":true,"message":{"id":"msg_3","model":"claude-sonnet-5-5","content":[],"usage":{"input_tokens":10,"output_tokens":20}}}"#;
        let t = tally(&format!("{CACHED}\n{sonnet}"));
        assert_eq!(t.usage.by_model.len(), 2);
        assert_eq!(t.usage.by_model["claude-sonnet-5-5"], Tokens { input: 10, output: 20, ..Tokens::default() });
    }

    #[test]
    fn an_update_reads_only_new_whole_lines_and_a_shorter_file_starts_over() {
        let dir = crate::testutil::temp_dir("usage-update");
        let file = dir.join("s.jsonl");
        let mut t = Tally::default();
        let (first, rest) = CACHED.split_at(40);
        std::fs::write(&file, format!("{ONE_MESSAGE}\n{first}")).unwrap();
        t.update(&file);
        assert_eq!(t.usage.total(), 2 + 656 + 46_301, "the cut last line waits");

        std::fs::write(&file, format!("{ONE_MESSAGE}\n{first}{rest}\n")).unwrap();
        t.update(&file);
        assert_eq!(t.usage.total(), 4 + 766 + 46_301 + 48_893, "the rest of the line is read, and msg_1 counts once");

        std::fs::write(&file, format!("{CACHED}\n")).unwrap();
        t.update(&file);
        assert_eq!(t.usage.total(), 2 + 110 + 46_301 + 2592, "a shorter file is a new file");
    }
}
