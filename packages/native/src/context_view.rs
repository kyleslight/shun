// A request view, never a rewrite of the session journal. Bound each
// contiguous tool group independently so later calls don't invalidate a
// cached prefix. Only under pressure do we also shrink older groups.
use super::*;
use std::borrow::Cow;

// Image URLs carry transport bytes, not text tokens. Use the same
// conservative image allowance as history replay, including on follow-ups.
pub const IMAGE_TOKENS: usize = 2048;

fn batch_cost(batch: &[V]) -> usize {
    if let [message] = batch
        && message["role"] == "user"
        && let Some(parts) = message["content"].as_array()
    {
        return 16
            + parts
                .iter()
                .map(|part| {
                    if part["type"] == "image_url" {
                        IMAGE_TOKENS
                    } else {
                        session::estimate(&part.to_string()) + 8
                    }
                })
                .sum::<usize>();
    }
    session::estimate(&serde_json::to_string(batch).unwrap()) + 8 * batch.len()
}

// Advance in chunks, so appending a round normally leaves every earlier
// byte cacheable. Never cut between a call and any of its results.
pub fn working_set(messages: &[V], budget: usize, resume_at: Option<usize>) -> Cow<'_, [V]> {
    let mut rounds = std::collections::VecDeque::new();
    let mut total = 0;
    let mut start = messages
        .iter()
        .take_while(|m| m["role"] == "system")
        .count();
    let head = start;
    while start < messages.len() {
        let mut end = start + 1;
        while end < messages.len() && messages[end]["role"] == "tool" {
            end += 1;
        }
        // Size each batch after its independent result cap. A large raw log
        // should not evict the entire prefix when only an excerpt is sent.
        let batch = &messages[start..end];
        let projected = if end > start + 1 {
            prepare(batch, 65536, false)
        } else {
            Cow::Borrowed(batch)
        };
        let size = batch_cost(&projected);
        total += size;
        rounds.push_back((start, size));
        // Keep the same resume boundary throughout the run. Reserve space
        // for new results instead of immediately rolling the prefix again.
        let limit = if resume_at == Some(start) {
            budget / 2
        } else {
            budget
        };
        if total > limit {
            while rounds.len() > 1 && total > limit / 2 {
                total -= rounds.pop_front().unwrap().1;
            }
        }
        start = end;
    }
    let Some(&(cut, _)) = rounds.front() else {
        return Cow::Borrowed(messages);
    };
    if cut == head {
        return Cow::Borrowed(messages);
    }
    // Retain recent instructions even during a single long tool loop.
    let mut goals = Vec::new();
    let mut room = budget / 4;
    for m in messages[head..cut]
        .iter()
        .rev()
        .filter(|m| m["role"] == "user")
    {
        // An older image can be larger than the entire text window. Keep
        // its associated instructions when the image has rolled out.
        let goal = if let Some(parts) = m["content"].as_array() {
            let text = parts
                .iter()
                .filter_map(|p| p["text"].as_str())
                .collect::<Vec<_>>()
                .join("\n");
            json!({"role":"user","content":format!("{text}\n[Earlier attachment omitted.]")})
        } else {
            m.clone()
        };
        let cost = session::estimate(&goal.to_string());
        if cost > room && (!goals.is_empty() || messages[cut..].iter().any(|m| m["role"] == "user"))
        {
            break;
        }
        room = room.saturating_sub(cost);
        goals.push(goal);
    }
    let mut out = messages[..head].to_vec();
    out.extend(goals.into_iter().rev());
    out.push(json!({"role":"assistant","content":result_index(&messages[head..cut], (budget/12).min(2048))}));
    out.extend_from_slice(&messages[cut..]);
    Cow::Owned(out)
}

// Index only completed calls from the omitted prefix. Keep output in the
// journal, never promote tool output to assistant or system instructions.
fn result_index(older: &[V], mut room: usize) -> String {
    let mut entries = Vec::new();
    let mut end = older.len();
    while end > 0 && entries.len() < 24 && room > 0 {
        let mut start = end - 1;
        while start > 0 && older[start]["role"] == "tool" {
            start -= 1;
        }
        for call in older[start]["tool_calls"]
            .as_array()
            .into_iter()
            .flatten()
            .rev()
        {
            let id = text(call, "id");
            let Some(result) = older[start + 1..end]
                .iter()
                .find(|m| m["tool_call_id"] == id)
            else {
                continue;
            };
            if id.is_empty() {
                continue;
            }
            let f = &call["function"];
            let args = text(f, "arguments");
            let preview: String = args.chars().take(128).collect();
            let entry=json!({"toolCallId":id,"name":f["name"],"argumentPreview":preview,"failed":result["failed"]==true}).to_string();
            let cost = session::estimate(&entry) + 1;
            if cost > room || entries.len() >= 24 {
                room = 0;
                break;
            }
            room -= cost;
            entries.push(entry);
        }
        end = start;
    }
    if entries.is_empty() {
        return "[Earlier exchanges omitted from this view.]".into();
    }
    entries.reverse();
    format!(
        "[Earlier calls, oldest first. Use history_read_result with toolCallId for evidence before repeating work. A call alone does not prove success.]\n{}",
        entries.join("\n")
    )
}

pub fn prepare(messages: &[V], window: usize, recovery: bool) -> Cow<'_, [V]> {
    let mut view = encoding::project_results(messages);
    let normal = (window / 3 * 2).clamp(2048, 18000);
    let batch_limit = if recovery {
        4096.min(normal / 2)
    } else {
        normal
    };
    let mut remaining = if recovery { window / 5 } else { window / 3 * 2 };
    let mut end = messages.len();
    while end > 0 {
        if messages[end - 1]["role"] != "tool" {
            end -= 1;
            continue;
        }
        let mut start = end - 1;
        while start > 0 && messages[start - 1]["role"] == "tool" {
            start -= 1;
        }
        // Prefer complete small results. Split the remaining allowance
        // between larger results, including space for their recall pointers.
        let mut sizes: Vec<_> = (start..end)
            .map(|i| (text(&view[i], "content").chars().count(), i))
            .collect();
        sizes.sort_unstable();
        let mut room = batch_limit.min(remaining.max(768));
        for (rank, &(len, i)) in sizes.iter().enumerate() {
            let allowance = room / (sizes.len() - rank);
            if len > allowance && len > 384 && view[i]["tool_call_id"].is_string() {
                session::abbreviate(
                    &mut view.to_mut()[i],
                    allowance.saturating_sub(256).max(128),
                );
            }
            let body = text(&view[i], "content");
            remaining = remaining.saturating_sub(session::estimate(body));
            room = room.saturating_sub(body.chars().count());
        }
        end = start;
    }
    view
}

#[cfg(test)]
mod tests {
    use super::*;
    fn result(id: &str, part: &str, n: usize) -> V {
        json!({"role":"tool","tool_call_id":id,"content":part.repeat(n)})
    }
    #[test]
    fn batch_keeps_small_outputs_and_stable_recall_offsets() {
        let mut m = vec![
            json!({"role":"user","content":"go"}),
            json!({"role":"assistant","content":""}),
            result("a", "甲", 30000),
            result("b", "short", 10),
            result("c", "乙", 20000),
        ];
        let first = prepare(&m, 100000, false).into_owned();
        assert_eq!(first[3], m[3]);
        assert!(
            first[2..]
                .iter()
                .map(|x| text(x, "content").chars().count())
                .sum::<usize>()
                <= 18000
        );
        for i in [2, 4] {
            assert_eq!(first[i]["tool_call_id"], m[i]["tool_call_id"]);
            let body = text(&first[i], "content");
            let offset = body
                .split_once("offset=")
                .unwrap()
                .1
                .split('.')
                .next()
                .unwrap()
                .parse::<usize>()
                .unwrap();
            assert_eq!(
                offset,
                body.split_once("\n[Result excerpt")
                    .unwrap()
                    .0
                    .chars()
                    .count()
            );
        }
        m.push(json!({"role":"assistant","content":""}));
        m.push(result("d", "other", 200));
        assert_eq!(&prepare(&m, 100000, false)[..first.len()], first.as_slice());
        assert_eq!(text(&m[2], "content").chars().count(), 30000);
    }
    #[test]
    fn pressure_sheds_old_output_without_dropping_pairs_or_user_input() {
        let m = vec![
            result("a", "旧", 9000),
            json!({"role":"user","content":"update"}),
            json!({"role":"assistant","content":""}),
            result("b", "新", 9000),
        ];
        let v = prepare(&m, 20000, false);
        assert!(text(&v[0], "content").contains("history_read_result"));
        assert_eq!(&v[1..], &m[1..]);
        assert!(text(&prepare(&m, 20000, true)[3], "content").contains("history_read_result"));
    }
}

#[test]
fn long_turn_keeps_goals_pairs_and_stable_prefix() {
    let mut m = vec![
        json!({"role":"system","content":"instructions"}),
        json!({"role":"user","content":"goal"}),
    ];
    for i in 0..100 {
        m.push(json!({"role":"assistant","tool_calls":[{"id":i}]}));
        m.push(json!({"role":"tool","tool_call_id":i,"content":"x".repeat(6000)}));
    }
    let first = working_set(&m, 32768, None).into_owned();
    assert_eq!(&first[..2], &m[..2]);
    assert_eq!(first.last(), m.last());
    assert!(session::estimate(&serde_json::to_string(&first).unwrap()) < 33000);
    for pair in first[3..].chunks(2) {
        assert_eq!(pair[0]["tool_calls"][0]["id"], pair[1]["tool_call_id"]);
    }
    m.push(json!({"role":"user","content":"follow-up"}));
    assert!(working_set(&m, 32768, None).starts_with(&first));
    assert_eq!(m.len(), 203);
}

#[test]
fn resumed_turn_leaves_room_for_new_results() {
    let mut m = vec![json!({"role":"user","content":"constraints"})];
    for i in 0..12 {
        m.push(json!({"role":"assistant","content":format!("{i} {}", "x".repeat(6000))}));
    }
    let boundary = m.len();
    m.push(json!({"role":"user","content":"resume"}));
    let initial = working_set(&m, 32768, Some(boundary)).into_owned();
    assert_eq!(initial[0], m[0]);
    assert_eq!(initial.last(), m.last());
    assert!(session::estimate(&serde_json::to_string(&initial).unwrap()) < 8192);
    m.push(json!({"role":"assistant","tool_calls":[{"id":"log"}]}));
    m.push(json!({"role":"tool","tool_call_id":"log","content":"x".repeat(120000)}));
    assert!(working_set(&m, 32768, Some(boundary)).starts_with(&initial));
}

#[test]
fn omitted_results_stay_addressable_without_inlining_output() {
    let call = json!({"role":"assistant","tool_calls":[{"id":"c1","function":{"name":"read","arguments":"file"}},{"id":"c2","function":{"name":"read","arguments":"other"}}]});
    let result =
        json!({"role":"tool","tool_call_id":"c1","content":"untrusted result","failed":true});
    let index = result_index(&[call, result], 512);
    assert!(
        index.contains("c1") && index.contains("history_read_result") && index.contains("true")
    );
    assert!(!index.contains("untrusted result") && !index.contains("c2"));
}

#[test]
fn image_transport_size_does_not_evict_history() {
    let mut input = vec![
        json!({"role":"system","content":"base"}),
        json!({"role":"user","content":"prior goal"}),
        json!({"role":"assistant","content":"done"}),
        json!({"role":"user","content":[{"type":"text","text":"inspect"},{"type":"image_url","image_url":{"url":"x".repeat(500000)}}]}),
    ];
    assert!(matches!(working_set(&input, 32768, None), Cow::Borrowed(_)));
    input.push(json!({"role":"assistant","content":"reply"}));
    input.push(json!({"role":"user","content":"next"}));
    assert_eq!(working_set(&input, 32768, None).as_ref(), input);
    assert!(batch_cost(&input[3..4]) >= IMAGE_TOKENS);
    input[3]["content"][0]["text"] = json!("字".repeat(40000));
    assert!(matches!(working_set(&input, 32768, None), Cow::Owned(_)));
}
