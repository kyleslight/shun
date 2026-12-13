// Read the last checkpoint on the imported conversation's active branch.
// Keep the display history untouched for browsing and exact history lookup.
use super::*;
use std::io::{BufRead, BufReader, Seek, SeekFrom};

pub struct Checkpoint {
    pub summary: String,
    pub start: usize,
    pub rounds: Vec<Vec<V>>,
}
struct Entry {
    offset: u64,
    parent: String,
    at: i64,
    checkpoint: Option<(String, String)>,
}

fn read_branch(mut reader: impl BufRead + Seek, owner: &str, turns: &[V]) -> Option<Checkpoint> {
    let mut lines = (&mut reader).split(b'\n');
    let first_line = lines.next()?.ok()?;
    let mut offset = first_line.len() as u64 + 1;
    let header: V = serde_json::from_slice(&first_line).ok()?;
    if header["type"] != "session" || header["id"] != owner {
        return None;
    }
    let mut index = HashMap::new();
    let mut tip = String::new();
    for line in lines {
        let line = line.ok()?;
        let pos = offset;
        offset += line.len() as u64 + 1;
        if line.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        let mut row: V = serde_json::from_slice(&line).ok()?;
        let id = text(&row, "id");
        if id.is_empty() {
            continue;
        }
        tip = id.to_string();
        let checkpoint = if row["type"] == "compaction" {
            let first = text(&row, "firstKeptEntryId").to_string();
            match row["summary"].take() {
                V::String(summary) if !summary.trim().is_empty() => Some((first, summary)),
                _ => None,
            }
        } else {
            None
        };
        let at = text(&row, "timestamp")
            .parse::<jiff::Timestamp>()
            .map(|t| t.as_millisecond())
            .unwrap_or(0);
        index.insert(
            tip.clone(),
            Entry {
                offset: pos,
                parent: text(&row, "parentId").to_owned(),
                at,
                checkpoint,
            },
        );
    }
    let mut selected = None;
    let mut path = vec![];
    while let Some(entry) = index.remove(&tip) {
        path.push(entry.offset);
        if selected.is_none() {
            selected = entry.checkpoint;
        }
        if let Some((first, _)) = &selected
            && first == &tip
            && entry.at > 0
        {
            // Only assistant rows in the imported display have timestamps.
            // Include the preceding user request even if the cut is mid-turn.
            let boundary = turns
                .iter()
                .position(|t| t["startedAt"].as_i64().is_some_and(|at| at >= entry.at))?;
            let start = turns[..boundary]
                .iter()
                .rposition(|t| t["role"] == "assistant")
                .map_or(0, |n| n + 1);
            return Some(Checkpoint {
                summary: selected?.1,
                rounds: restore(&mut reader, path, &turns[start..]).unwrap_or_default(),
                start,
            });
        }
        tip = entry.parent;
    }
    None
}
pub fn load(owner: &str, turns: &[V]) -> Option<Checkpoint> {
    if !safe(owner) || turns.is_empty() {
        return None;
    }
    let suffix = format!("_{owner}.jsonl");
    let mut files = fs::read_dir(root().join("sessions"))
        .ok()?
        .flatten()
        .filter(|f| f.file_name().to_string_lossy().ends_with(&suffix))
        .map(|f| f.path())
        .collect::<Vec<_>>();
    files.sort();
    let file = fs::File::open(files.last()?).ok()?;
    read_branch(BufReader::new(file), owner, turns)
}

#[test]
fn restore_only_the_active_branch_and_preserve_the_question() {
    let journal = r#"{"type":"session","id":"owner"}
{"id":"first","timestamp":"2026-01-01T00:00:00Z"}
{"type":"compaction","id":"summary","parentId":"first","firstKeptEntryId":"first","summary":"kept"}
{"type":"compaction","id":"other","parentId":"first","firstKeptEntryId":"first","summary":"discarded"}
{"id":"end","parentId":"summary"}"#;
    let turns = vec![
        json!({"role":"assistant","startedAt":1}),
        json!({"role":"user"}),
        json!({"role":"assistant","startedAt":1800000000000i64}),
    ];
    let c = read_branch(std::io::Cursor::new(journal), "owner", &turns).unwrap();
    assert_eq!((c.summary.as_str(), c.start), ("kept", 1));
    assert!(read_branch(std::io::Cursor::new(journal), "other", &turns).is_none());
    assert!(read_branch(std::io::Cursor::new("bad input"), "owner", &turns).is_none());
}

// Restore only complete exchanges. A mismatched import uses the display
// transcript instead of combining unrelated branches or dropping newer input.
fn restore(reader: &mut (impl BufRead + Seek), path: Vec<u64>, turns: &[V]) -> Option<Vec<Vec<V>>> {
    let mut users = turns
        .iter()
        .filter(|t| t["role"] == "user" && !t["backgroundUpdate"].is_object())
        .map(|t| text(t, "content"));
    let mut rounds: Vec<Vec<V>> = vec![];
    let mut pending = std::collections::HashSet::new();
    let mut line = String::new();
    for offset in path.into_iter().rev() {
        reader.seek(SeekFrom::Start(offset)).ok()?;
        line.clear();
        reader.read_line(&mut line).ok()?;
        let row: V = serde_json::from_str(&line).ok()?;
        if row["type"] != "message" {
            continue;
        }
        let m = &row["message"];
        let role = text(m, "role");
        if role == "assistant" && matches!(text(m, "stopReason"), "aborted" | "error") {
            continue;
        }
        let plain;
        let blocks = if let Some(s) = m["content"].as_str() {
            plain = vec![json!({"type":"text","text":s})];
            &plain
        } else {
            m["content"].as_array()?
        };
        let content = blocks
            .iter()
            .filter(|b| b["type"] == "text")
            .map(|b| text(b, "text"))
            .collect::<Vec<_>>()
            .join("\n");
        if role == "toolResult" {
            let id = text(m, "toolCallId");
            if !pending.remove(id) {
                return None;
            }
            rounds
                .last_mut()?
                .push(json!({"role":"tool","tool_call_id":id,"content":content}));
            continue;
        }
        if !pending.is_empty() {
            return None;
        }
        let mut msg = json!({"role":role,"content":content});
        match role {
            "user" => {
                if users.next()? != content {
                    return None;
                }
            }
            "assistant" => {
                let mut calls = vec![];
                for b in blocks.iter().filter(|b| b["type"] == "toolCall") {
                    let id = text(b, "id");
                    if id.is_empty()
                        || text(b, "name").is_empty()
                        || !b["arguments"].is_object()
                        || !pending.insert(id.to_owned())
                    {
                        return None;
                    }
                    calls.push(json!({"id":id,"type":"function","function":{"name":b["name"],"arguments":b["arguments"].to_string()}}));
                }
                if !calls.is_empty() {
                    msg["tool_calls"] = V::Array(calls)
                } else if content.is_empty() {
                    continue;
                }
            }
            _ => return None,
        }
        rounds.push(vec![msg]);
    }
    (pending.is_empty() && users.next().is_none()).then_some(rounds)
}

#[test]
fn retained_calls_must_match_their_results_and_active_user_turns() {
    let journal = r#"{"type":"session","id":"owner"}
{"type":"message","id":"q","timestamp":"2026-01-01T00:00:00Z","message":{"role":"user","content":[{"type":"text","text":"继续"}]}}
{"type":"message","id":"a","parentId":"q","message":{"role":"assistant","content":[{"type":"toolCall","id":"call","name":"read","arguments":{"path":"a"}}]}}
{"type":"message","id":"r","parentId":"a","message":{"role":"toolResult","toolCallId":"call","content":[{"type":"text","text":"source"}]}}
{"type":"compaction","id":"summary","parentId":"r","firstKeptEntryId":"q","summary":"kept"}"#;
    let check = |s: &str, q: &str| {
        read_branch(
            std::io::Cursor::new(s),
            "owner",
            &[
                json!({"role":"user","content":q}),
                json!({"role":"assistant","startedAt":1800000000000i64}),
            ],
        )
        .unwrap()
        .rounds
    };
    let rounds = check(journal, "继续");
    assert_eq!(rounds.len(), 2);
    assert_eq!(
        rounds[1][0]["tool_calls"][0]["function"]["arguments"],
        r#"{"path":"a"}"#
    );
    assert_eq!(rounds[1][1]["content"], "source");
    assert!(check(journal, "different").is_empty());
    assert!(
        check(
            &journal.replace(r#""toolCallId":"call""#, r#""toolCallId":"other""#),
            "继续"
        )
        .is_empty()
    );
}
