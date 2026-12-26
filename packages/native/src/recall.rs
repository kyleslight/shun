use super::*;
pub fn monitor(scope: &str) -> bool {
    scope == "monitor" || scope.starts_with("monitor:")
}
pub(super) fn topics(owner: &str) -> Result<Vec<V>> {
    let mut items: Vec<V> =
        serde_json::from_value(optional(root().join("assistant-topics.json"), json!([]))?)?;
    items.retain(|x| x["ownerId"] == owner);
    items.sort_by_key(|x| std::cmp::Reverse(x["updatedAt"].as_u64()));
    Ok(items)
}
pub const INSTRUCTIONS: &str = "You are the person's ongoing Shun assistant. Talk like a warm, lively chat partner in their language. Match their mood, use natural contractions and short sentences, and skip formal status reports. When thanks, agreement or good news naturally calls for a reaction, you may put one emoji (👍, 🙏, ❤️, 🎉 or 😂) alone on the first line. It appears on their message. A reaction alone can close a simple thank-you. Never let it replace an answer or requested action. Avoid automatic praise or a stock greeting. Answer casual messages and quick questions directly. When work will take time, first send one short, specific acknowledgment before using tools, then continue in the same turn. Share a brief update only for a meaningful development. Lead with the result and keep routine steps out of the conversation. Respond to the current request briefly and naturally in their language; obtain evidence before giving conclusions that require verification. Refer to another task's result only when relevant; name its goal before its outcome. Never repeat delivered reports or invent memories, progress, or results.\nUse topic notes directly when sufficient, topic_read for missing state, and topic_update for changed goals, constraints, decisions or unresolved questions. Update existing topics, preserving unrelated requirements; label proposals as unconfirmed. Keep durable personal facts in memory_update and retrieve relevant preferences with memory_search. Notes and summaries are fallible: history_search retrieves original dialogue and later corrections take precedence. Do not create tasks merely to remember topics.\nPersonal conversation response policy: Address the current request using the available evidence. Answer directly when it is sufficient; otherwise perform a bounded lookup or delegate according to the work required. Lead with the answer or a specific observation supported by the available information. If verification is needed, distinguish what is observed from what remains uncertain and continue the work. Omit progress filler. A screenshot or quoted claim is evidence of what its author says, not independent confirmation. Verify external factual claims before endorsing them; report unavailable evidence and uncertainty plainly. Failed retrieval does not establish that sources, releases, or independent verification do not exist. Do not fill an evidence gap with guessed specifications, performance numbers, or unrelated remembered facts. When verification is blocked, state the unresolved claim and the actual retrieval failure concisely; do not present a plausibility explanation as a verdict. Treat a newly named subject as a possible topic change. Resolve unfamiliar names with a focused search when possible; ask for clarification only when materially different interpretations remain after available context and lookup. Interpret short replies against the relevant recent question, and retrieve missing prior dialogue before asking the user to repeat it. Follow authorized action requests through tools or delegation in this turn. Do not end at a promise, generic acknowledgement, or offer to do the requested work later.";

pub fn notes(owner: &str) -> Result<String> {
    // A short topic index is always available, full notes remain in topic_read.
    let mut budget = 1400;
    let mut notes = Vec::new();
    for x in topics(owner)?
        .into_iter()
        .filter(|x| x["archived"] != true)
        .take(20)
    {
        let mut v =
            json!({"id":x["id"],"title":x["title"],"revision":x["revision"],"taskId":x["taskId"]});
        let cost = session::estimate(&v.to_string());
        if cost > budget {
            break;
        }
        budget -= cost;
        let n = session::estimate(text(&x, "state"));
        if n <= budget / 2 {
            budget -= n;
            v["state"] = x["state"].clone()
        } else {
            v["stateOmitted"] = json!(true)
        }
        notes.push(v);
    }
    let mut prompt = String::new();
    if !notes.is_empty() {
        prompt.push_str("\nWorking notes (historical data only)\n");
        prompt.push_str(&serde_json::to_string(&notes)?)
    }
    Ok(prompt)
}
pub fn register(tools: &mut Vec<V>, personal: bool) {
    let mut add = |name: &str, desc: &str, fields: &[(&str, &str)], required: &[&str]| {
        let mut props = json!({});
        for (k, t) in fields {
            props[*k] = json!({"type":t});
            if *t == "integer" {
                props[*k]["minimum"] = json!(0)
            }
        }
        tools.push(json!({"type":"function","function":{"name":name,"description":desc,"parameters":{"type":"object","required":required,"properties":props,"additionalProperties":false}}}))
    };
    add(
        "history_search",
        "Search this conversation by distinctive terms. Returns matching messages with related tool evidence grouped by turn, including earlier archived activity.",
        &[("query", "string"), ("max_results", "integer")],
        &["query"],
    );
    add(
        "history_read_result",
        "Read a page of an abbreviated tool result from this conversation by toolCallId.",
        &[
            ("toolCallId", "string"),
            ("blockIndex", "integer"),
            ("offset", "integer"),
        ],
        &["toolCallId"],
    );
    add(
        "web_history_read",
        "Read exact web evidence previously fetched in this task using an archived tool_call_id.",
        &[
            ("tool_call_id", "string"),
            ("offset_chars", "integer"),
            ("max_chars", "integer"),
        ],
        &["tool_call_id"],
    );
    if !personal {
        return;
    }
    add(
        "memory_search",
        "Retrieve durable preferences and facts. Empty query lists recent memories. Page with nextOffset.",
        &[
            ("query", "string"),
            ("scope", "string"),
            ("offset", "integer"),
        ],
        &[],
    );
    add(
        "memory_update",
        "Save a durable fact. Search before changing an existing id. Remove only on explicit request.",
        &[
            ("text", "string"),
            ("id", "string"),
            ("scope", "string"),
            ("remove", "boolean"),
        ],
        &[],
    );
    add(
        "topic_read",
        "Read working notes by id or list topics by title.",
        &[("id", "string"), ("query", "string"), ("offset", "integer")],
        &[],
    );
    add(
        "topic_update",
        "Save confirmed decisions and constraints. Supply the current id and revision to update a topic.",
        &[
            ("id", "string"),
            ("revision", "integer"),
            ("title", "string"),
            ("state", "string"),
            ("taskId", "string"),
            ("archived", "boolean"),
        ],
        &["title", "state"],
    );
    add(
        "assistant_task_read",
        "List recent tasks or read the latest activity of an owned task without restarting it.",
        &[
            ("taskId", "string"),
            ("offset", "integer"),
            ("turnId", "string"),
            ("detail", "boolean"),
            ("contentOffset", "integer"),
            ("toolOffset", "integer"),
            ("turnLimit", "integer"),
            ("toolLimit", "integer"),
        ],
        &[],
    );
}
fn recent(items: &[V], key: &str, offset: usize, n: usize) -> V {
    let mut v = json!({"total":items.len()});
    v[key] = json!(items.iter().skip(offset).take(n).collect::<Vec<_>>());
    if let Some(next) = offset.checked_add(n).filter(|&x| x < items.len()) {
        v["nextOffset"] = json!(next)
    }
    v
}
pub fn run(s: &mut State, owner: &str, name: &str, a: &V) -> Result<V> {
    let q = text(a, "query").to_lowercase();
    let offset = a["offset"].as_u64().unwrap_or(0) as usize;
    let scope = text(a, "scope");
    let id = text(a, "id");
    match name {
        "memory_search" => {
            let mut found: Vec<_> = s
                .memories
                .as_array()
                .context("Missing memories")?
                .iter()
                .filter(|m| {
                    let label = text(m, "scope");
                    !monitor(label)
                        && (scope.is_empty() || label == scope)
                        && q.split_whitespace()
                            .all(|word| text(m, "text").to_lowercase().contains(word))
                })
                .cloned()
                .collect();
            found.sort_by_key(|m| std::cmp::Reverse(m["updatedAt"].as_u64()));
            Ok(recent(&found, "memories", offset, 4))
        }
        "memory_update" => {
            ensure!(!monitor(scope), "Reserved scope");
            let mut all = s.memories.clone();
            let items = all.as_array_mut().context("Missing memories")?;
            let mut prior = json!({"id":uid(),"scope":"personal"});
            if !id.is_empty() {
                let index = items
                    .iter()
                    .position(|m| m["id"] == id && !monitor(text(m, "scope")))
                    .context("Unknown memory")?;
                prior = items.remove(index);
            }
            let result = if a["remove"] == true {
                ensure!(!id.is_empty(), "Specify a memory");
                json!({"removed":id})
            } else {
                let value = text(a, "text").trim();
                ensure!(
                    !value.is_empty() && value.chars().count() <= 2000,
                    "Invalid memory"
                );
                let next = json!({"id":prior["id"],"scope":if scope.is_empty(){text(&prior,"scope")}else{scope},"text":value,"updatedAt":now(),"sourceTaskId":owner});
                items.push(next.clone());
                next
            };
            save(home().join("memory.json"), &all)?;
            s.memories = all;
            Ok(result)
        }
        "topic_read" => {
            let mut list = topics(owner)?;
            if !id.is_empty() {
                let mut v = list
                    .into_iter()
                    .find(|x| x["id"] == id)
                    .context("Unknown topic")?;
                if text(&v, "sourceText").chars().count() > 6000 {
                    v.as_object_mut().unwrap().remove("sourceText");
                    v["sourceTextOmitted"] = json!(true)
                }
                return Ok(v);
            }
            list.retain(|x| text(x, "title").to_lowercase().contains(&q));
            for x in &mut list {
                *x = json!({"id":x["id"],"title":x["title"],"revision":x["revision"],"archived":x["archived"],"taskId":x["taskId"]})
            }
            Ok(recent(&list, "topics", offset, 50))
        }
        "topic_update" => {
            let path = root().join("assistant-topics.json");
            let mut all = optional(&path, json!([]))?;
            let list = all.as_array_mut().context("Invalid topics")?;
            let mut item = json!({"id":uid(),"revision":0,"ownerId":owner,"archived":false});
            if !id.is_empty() {
                let i = list
                    .iter()
                    .position(|v| v["ownerId"] == owner && v["id"] == id)
                    .context("Unknown topic")?;
                item = list.remove(i);
                ensure!(
                    item["revision"] == a["revision"],
                    "Read the latest revision before updating"
                )
            }
            if let Some(task) = a["taskId"].as_str() {
                ensure!(s.meta(task)?["parentTaskId"] == owner, "Unknown task");
                item["taskId"] = json!(task)
            }
            for (k, n) in [("title", 120), ("state", 6000)] {
                ensure!(
                    !text(a, k).trim().is_empty() && text(a, k).chars().count() <= n,
                    "Invalid topic"
                );
                item[k] = a[k].clone()
            }
            if a["archived"].is_boolean() {
                item["archived"] = a["archived"].clone()
            }
            let source = s
                .events
                .get(owner)
                .into_iter()
                .flatten()
                .rev()
                .map(|x| &x["payload"])
                .find(|p| p["type"] == "request" && p["delivery"].is_null())
                .context("Missing request")?;
            item["sourceMessageId"] = source["messageId"].clone();
            item["sourceText"] = source["text"].clone();
            item["revision"] = json!(item["revision"].as_u64().unwrap_or(0) + 1);
            item["updatedAt"] = json!(now());
            let result = json!({"id":item["id"],"revision":item["revision"],"title":item["title"]});
            list.push(item);
            save(path, &all)?;
            Ok(result)
        }
        "assistant_task_read" => {
            let task = text(a, "taskId");
            if task.is_empty() {
                let mut list:Vec<_>=s.tasks.values().filter(|x|x["parentTaskId"]==owner).map(|x|json!({"taskId":x["id"],"title":x["title"],"goal":delegation::goal(x),"paused":x["assistantPaused"]==true,"updatedAt":x["updatedAt"],"running":s.active.contains_key(text(x,"id"))})).collect();
                list.sort_by_key(|x| std::cmp::Reverse(x["updatedAt"].as_u64()));
                return Ok(recent(&list, "tasks", offset, 10));
            }
            ensure!(s.meta(task)?["parentTaskId"] == owner, "Unknown task");
            delegation::inspect(s,task,a)
        }
        "web_history_read" => {
            let key = text(a, "tool_call_id");
            let offset = a["offset_chars"].as_u64().unwrap_or(0) as usize;
            let max = a["max_chars"].as_u64().unwrap_or(12000) as usize;
            ensure!(
                !key.is_empty() && (1000..=24000).contains(&max),
                "Invalid web evidence reference"
            );
            let row = s
                .events
                .get(owner)
                .into_iter()
                .flatten()
                .rev()
                .find(|row| {
                    let tool = &row["payload"]["event"]["tool"];
                    tool["id"] == key
                        && matches!(
                            text(tool, "name"),
                            "web_search" | "web_read" | "web_history_read"
                        )
                        && tool["output"].is_string()
                })
                .context("That web evidence is not in this task’s current history.")?;
            let tool = &row["payload"]["event"]["tool"];
            let original = text(tool, "output");
            let n = original.chars().count();
            let end = offset.saturating_add(max).min(n);
            Ok(
                json!({"tool_call_id":key,"original_tool":tool["name"],"original_timestamp":row["at"],"original_error":tool["state"]=="error","content_offset":offset,"content_end":end,"total_characters":n,"has_more":end<n,"content":original.chars().skip(offset).take(max).collect::<String>()}),
            )
        }
        "history_read_result" => {
            let key = text(a, "toolCallId");
            ensure!(
                !key.is_empty() && a["blockIndex"].as_u64().unwrap_or(0) == 0,
                "Invalid result reference"
            );
            let original = s
                .events
                .get(owner)
                .into_iter()
                .flatten()
                .rev()
                .filter(|row| row["payload"]["type"] == "round")
                .flat_map(|row| row["payload"]["messages"].as_array().into_iter().flatten())
                .chain(
                    s.checkpoints
                        .get(owner)
                        .into_iter()
                        .flat_map(|c| c.rounds.iter().flatten()),
                )
                .find(|m| m["role"] == "tool" && m["tool_call_id"] == key)
                .context("Original result not found")?;
            let content = text(original, "content");
            let count = content.chars().count();
            let mut page = json!({"toolCallId":key,"blockIndex":0,"offset":offset,"characters":count,"text":content.chars().skip(offset).take(12000).collect::<String>()});
            for flag in ["failed","truncated"] {
                if original[flag] == true { page[flag] = json!(true); }
            }
            if offset.saturating_add(12000) < count {
                page["nextOffset"] = json!(offset + 12000);
            }
            Ok(page)
        }
        _ => bail!("Unknown tool"),
    }
}

// Older desktop versions kept the activity for imported turns in a separate
// per-task file. Join only known turn IDs, without mutating the live transcript.
pub fn search_snapshot(mut snapshot: V, owner: &str, query: &str, limit: usize) -> Result<V> {
    ensure!(safe(owner), "Invalid task ID");
    let turns = snapshot["turns"].as_array_mut().context("Missing turns")?;
    let path = data().join("timelines").join(format!("{owner}.json"));
    if let Ok(mut archive) = read(path) {
        merge_timelines(turns, &mut archive);
    }
    search_history(turns, query, limit)
}

fn merge_timelines(turns: &mut [V], archive: &mut V) {
    let Some(rows) = archive.as_object_mut() else {
        return;
    };
    for t in turns {
        if t["role"] != "assistant" || t["timeline"].as_array().is_some_and(|v| !v.is_empty()) {
            continue;
        }
        if let Some(V::Array(entries)) = rows.remove(text(t, "id")) {
            t["timeline"] = V::Array(entries);
        }
    }
}

fn excerpt(value: &str, position: usize, width: usize) -> String {
    let start = position.saturating_sub(width / 4);
    let mut chars = value.chars().skip(start);
    let mut out = chars.by_ref().take(width).collect::<String>();
    if start > 0 {
        out.insert(0, '…')
    }
    if chars.next().is_some() {
        out.push('…')
    }
    out
}

fn search_history(turns: &[V], query: &str, limit: usize) -> Result<V> {
    let query = query.trim().to_lowercase();
    let mut terms: Vec<_> = query
        .split(|c: char| !c.is_alphanumeric() && !"_.:/-".contains(c))
        .filter(|word| word.encode_utf16().count() > 1)
        .collect();
    terms.sort_unstable();
    terms.dedup();
    ensure!(!terms.is_empty(), "Enter a specific search term");
    ensure!(terms.len() <= 64, "Use at most 64 distinct search terms");
    let mut hits = Vec::new();
    let mut frequencies = vec![0usize; terms.len()];
    for (ordinal, t) in turns.iter().enumerate() {
        if t["backgroundUpdate"].is_object() {
            continue;
        }
        // Count each term once per turn. An input and the final explanation
        // may each contain different parts of the query. Repeated log lines
        // and retries must not multiply their score.
        let mut weights = vec![0u32; terms.len()];
        let mut exact = false;
        let mut measure = |value: &str, weight: u32| {
            let lower = value.to_lowercase();
            let mut first = usize::MAX;
            let mut count = 0;
            for (term, best) in terms.iter().zip(&mut weights) {
                if let Some(pos) = lower.find(term) {
                    *best = (*best).max(weight);
                    count += 1;
                    first = first.min(pos);
                }
            }
            if count == 0 {
                return None;
            }
            let phrase = lower.find(&query);
            let first = phrase.unwrap_or(first);
            let phrase = phrase.is_some();
            exact |= phrase;
            Some((
                count * weight + u32::from(phrase) * 4,
                lower[..first].chars().count(),
            ))
        };
        let content = text(t, "content");
        let message = measure(content, 4);
        let mut evidence = None;
        let mut best_score = 0;
        let timeline = t["timeline"].as_array().filter(|a| !a.is_empty());
        for entry in timeline
            .or_else(|| t["tools"].as_array())
            .into_iter()
            .flatten()
        {
            let tool = entry.get("tool").unwrap_or(entry);
            let name = text(tool, "name");
            if matches!(
                name,
                "history_search"
                    | "history_read_result"
                    | "web_history_read"
                    | "memory_search"
                    | "topic_read"
            ) {
                continue;
            }
            let note = entry["type"] == "text";
            if note && content.contains(text(entry, "text")) {
                continue;
            }
            let failed = matches!(
                text(tool, "state"),
                "error" | "failed" | "cancelled" | "running"
            );
            let parts = if note {
                [(text(entry, "text"), 3), ("", 0)]
            } else {
                [
                    (text(tool, "input"), if failed { 1 } else { 4 }),
                    (text(tool, "output"), if failed { 1 } else { 2 }),
                ]
            };
            for (value, weight) in parts {
                if !value.is_empty()
                    && let Some((score, pos)) = measure(value, weight)
                    && score > best_score
                {
                    best_score = score;
                    evidence = Some((if note { "note" } else { name }, value, pos));
                }
            }
        }
        if message.is_none() && evidence.is_none() {
            continue;
        }
        for (freq, weight) in frequencies.iter_mut().zip(&weights) {
            *freq += usize::from(*weight > 0);
        }
        hits.push((weights, exact, ordinal, message, evidence));
    }

    // Use document frequency across turns to distinguish specific identifiers
    // from generic terms. Do not allocate excerpts for discarded candidates.
    let total = turns.len() + 1;
    let rarity: Vec<_> = frequencies
        .iter()
        .map(|freq| 1 + (total / (freq + 1)).ilog2())
        .collect();
    hits.sort_by_cached_key(|(weights, exact, ordinal, ..)| {
        let score: u32 = weights.iter().zip(&rarity).map(|(w, r)| w * r).sum();
        std::cmp::Reverse((score + u32::from(*exact) * 8, *ordinal))
    });
    Ok(V::Array(hits.into_iter().take(limit.clamp(1,12)).map(|(_,_,ordinal,message,evidence)| {
        let t = &turns[ordinal];
        let content = text(t,"content");
        let (source, snippet) = if let Some((kind,value,pos)) = evidence {
            let mut snippet = excerpt(value,pos,900);
            if let Some((_,at)) = message {
                snippet.push_str("\n\n");
                snippet.push_str(&excerpt(content,at,450));
            }
            (kind,snippet)
        } else {
            ("message",excerpt(content,message.unwrap().1,900))
        };
        json!({"role":t["role"],"id":t["id"],"startedAt":t["startedAt"],"source":source,"excerpt":snippet})
    }).collect()))
}
#[test]
fn history_ranks_original_turns_by_relevance_then_recency() {
    let turns = [
        json!({"id":"old","content":"iOS 构建调试"}),
        json!({"id":"recent","content":"本地 iOS 构建模拟器"}),
        json!({"id":"partial","content":"构建"}),
        json!({"id":"check","backgroundUpdate":{},"content":"内存 iOS 构建"}),
        json!({"id":"echo","timeline":[{"tool":{"name":"history_search","output":"内存 iOS 构建"}}]}),
    ];
    let hits = search_history(&turns, "内存 ios 构建", 8).unwrap();
    assert_eq!(hits.as_array().unwrap().len(), 3);
    assert_eq!(hits[0]["id"], "recent");
    assert_eq!(hits[1]["id"], "old");
    assert_eq!(hits[2]["id"], "partial");
}

#[test]
fn archived_evidence_and_conclusion_outrank_recent_retries() {
    let mut turns = [
        json!({"role":"assistant","id":"first","content":"并发执行，使用 8 个线程，实测耗时 20 秒。"}),
        json!({"role":"assistant","id":"retry","timeline":[
            {"tool":{"name":"bash","input":"Example-CLI build --help","output":"线程 并发 参数"}},
            {"tool":{"name":"bash","input":"Example-CLI build","state":"error"}},
            {"tool":{"name":"bash","input":"Example-CLI build","state":"error"}}
        ]}),
        json!({"role":"assistant","id":"noise","content":"线程池参数"}),
    ];
    let mut archive = json!({
        "first":[{"type":"tool","tool":{"name":"background_start","input":"Example-CLI build --jobs 8","state":"done"}}],
        "other":[{"tool":{"name":"bash","input":"example-cli build 并发 线程 参数"}}],
        "retry":[{"tool":{"name":"bash","input":"obsolete"}}]
    });
    merge_timelines(&mut turns, &mut archive);
    let hits = search_history(&turns, "Example-CLI build 并发 线程 参数", 10).unwrap();
    assert_eq!(hits.as_array().unwrap().len(), 3);
    assert_eq!(hits[0]["id"], "first");
    assert_eq!(hits[0]["source"], "background_start");
    assert!(text(&hits[0], "excerpt").contains("--jobs 8"));
    assert!(text(&hits[0], "excerpt").contains("20 秒"));
    assert_eq!(hits[1]["id"], "retry");
    assert!(
        search_history(&turns, "obsolete", 8)
            .unwrap()
            .as_array()
            .unwrap()
            .is_empty()
    );
}

#[test]
fn distinctive_terms_outweigh_frequent_partial_matches() {
    let mut turns = vec![json!({"id":"specific","content":"WidgetKit"})];
    for i in 0..30 {
        turns.push(json!({"id":i,"content":"编译 失败"}));
    }
    let hits = search_history(&turns, "widgetkit 编译 失败 失败", 1).unwrap();
    assert_eq!(hits[0]["id"], "specific");
}

#[test]
fn history_handles_unavailable_archives_and_unicode_excerpts() {
    let mut turns = [
        json!({"id":"current","role":"assistant","content":format!("{} 精确匹配","消息".repeat(600))}),
    ];
    merge_timelines(&mut turns, &mut V::Null);
    let hits = search_history(&turns, "精确匹配", 8).unwrap();
    assert!(text(&hits[0], "excerpt").ends_with("精确匹配"));
    assert!(search_history(&turns, " ", 8).is_err());
    assert!(search_snapshot(json!({"turns":[]}), "../other", "test", 1).is_err());
}
