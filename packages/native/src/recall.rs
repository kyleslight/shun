use super::*;
pub fn monitor(scope: &str) -> bool {
    scope == "monitor" || scope.starts_with("monitor:")
}
fn topics(owner: &str) -> Result<Vec<V>> {
    let mut items: Vec<V> =
        serde_json::from_value(optional(root().join("assistant-topics.json"), json!([]))?)?;
    items.retain(|x| x["ownerId"] == owner);
    items.sort_by_key(|x| std::cmp::Reverse(x["updatedAt"].as_u64()));
    Ok(items)
}
pub fn context(owner: &str) -> Result<String> {
    let mut budget = 6000;
    let notes=topics(owner)?.into_iter().filter(|x|x["archived"]!=true).take(20).map(|x|{
 let mut v=json!({"id":x["id"],"title":x["title"],"revision":x["revision"],"taskId":x["taskId"]});
 let n=text(&x,"state").chars().count();
 if n<=budget {budget-=n;v["state"]=x["state"].clone()}else{v["stateOmitted"]=json!(true)}
 v
 }).collect::<Vec<_>>();
    let mut prompt = String::from(
        "You are the person's ongoing Shun assistant. Respond to the current request briefly and naturally in their language; obtain evidence before giving conclusions that require verification. Refer to another task's result only when relevant; name its goal before its outcome. Never repeat delivered reports or invent memories, progress, or results.\nUse topic notes directly when sufficient, topic_read for missing state, and topic_update for changed goals, constraints, decisions or unresolved questions. Update existing topics, preserving unrelated requirements; label proposals as unconfirmed. Keep durable personal facts in memory_update and retrieve relevant preferences with memory_search. Notes and summaries are fallible: history_search retrieves original dialogue and later corrections take precedence. Do not create tasks merely to remember topics.\nPersonal conversation response policy: Address the current request using the available evidence. Answer directly when it is sufficient; otherwise perform a bounded lookup or delegate according to the work required. Tool calls may be your first response. If you give an opening, keep it brief and distinguish what is observed, claimed, inferred, and verified. A screenshot or quoted claim is evidence of what its author says, not independent confirmation. Verify external factual claims before endorsing them; report unavailable evidence and uncertainty plainly. Failed retrieval does not establish that sources, releases, or independent verification do not exist. Do not fill an evidence gap with guessed specifications, performance numbers, or unrelated remembered facts. When verification is blocked, state the unresolved claim and the actual retrieval failure concisely; do not present a plausibility explanation as a verdict. Treat a newly named subject as a possible topic change. Resolve unfamiliar names with a focused search when possible; ask for clarification only when materially different interpretations remain after available context and lookup. Interpret short replies against the relevant recent question, and retrieve missing prior dialogue before asking the user to repeat it. Follow authorized action requests through tools or delegation in this turn. Do not end at a promise, generic acknowledgement, or offer to do the requested work later.",
    );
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
        "Find original messages or tool results in this conversation.",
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
                let mut list:Vec<_>=s.tasks.values().filter(|x|x["parentTaskId"]==owner).map(|x|json!({"taskId":x["id"],"title":x["title"],"updatedAt":x["updatedAt"],"running":s.active.contains_key(text(x,"id"))})).collect();
                list.sort_by_key(|x| std::cmp::Reverse(x["updatedAt"].as_u64()));
                return Ok(recent(&list, "tasks", offset, 10));
            }
            ensure!(s.meta(task)?["parentTaskId"] == owner, "Unknown task");
            let snap = s.snapshot(task, None)?;
            let mut turns = vec![];
            for t in snap["turns"]
                .as_array()
                .into_iter()
                .flatten()
                .rev()
                .take(a["turnLimit"].as_u64().unwrap_or(2).min(10) as usize)
            {
                let tools=t["tools"].as_array().into_iter().flatten().rev().take(a["toolLimit"].as_u64().unwrap_or(3).min(10) as usize).map(|v|json!({"id":v["id"],"name":v["name"],"state":v["state"],"output":text(v,"output").chars().take(400).collect::<String>()})).collect::<Vec<_>>();
                turns.push(json!({"role":t["role"],"content":text(t,"content").chars().take(2400).collect::<String>(),"tools":tools}))
            }
            turns.reverse();
            Ok(json!({"task":snap["task"],"turns":turns}))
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
            if offset.saturating_add(12000) < count {
                page["nextOffset"] = json!(offset + 12000);
            }
            Ok(page)
        }
        "history_search" => {
            ensure!(!q.trim().is_empty(), "Enter a query");
            let snap = s.snapshot(owner, None)?;
            search_history(
                snap["turns"].as_array().context("Missing turns")?,
                &q,
                a["max_results"].as_u64().unwrap_or(8) as usize,
            )
        }
        _ => bail!("Unknown tool"),
    }
}

fn search_history(turns: &[V], query: &str, limit: usize) -> Result<V> {
    let terms: Vec<_> = query
        .split(|c: char| !c.is_alphanumeric() && !"_.:/-".contains(c))
        .filter(|word| word.encode_utf16().count() > 1)
        .collect();
    ensure!(!terms.is_empty(), "Enter a specific search term");
    let mut hits = Vec::new();
    for (ordinal, t) in turns.iter().enumerate() {
        if t["backgroundUpdate"].is_object() {
            continue;
        }
        let mut record = |kind: &str, value: &str| {
            let lower = value.to_lowercase();
            let mut score = 0;
            let mut first = usize::MAX;
            for term in &terms {
                if let Some(pos) = lower.find(term) {
                    score += 10;
                    first = first.min(pos);
                }
            }
            if score == 0 {
                return;
            }
            if lower.contains(query) {
                score += 20;
            }
            let start = lower[..first].chars().count().saturating_sub(220);
            let excerpt = value.chars().skip(start).take(900).collect::<String>();
            let hit = json!({"role":t["role"],"id":t["id"],"startedAt":t["startedAt"],"source":kind,"excerpt":excerpt});
            hits.push((score, ordinal, hit));
        };
        record("message", text(t, "content"));
        let timeline = t["timeline"].as_array().filter(|a| !a.is_empty());
        for entry in timeline
            .or_else(|| t["tools"].as_array())
            .into_iter()
            .flatten()
        {
            if entry["type"] == "text" {
                let note = text(entry, "text");
                if !text(t, "content").contains(note) {
                    record("note", note);
                }
                continue;
            }
            let tool = entry.get("tool").unwrap_or(entry);
            let name = text(tool, "name");
            if matches!(
                name,
                "history_search" | "memory_search" | "topic_read" | "history_read_result"
            ) {
                continue;
            }
            record(
                name,
                &format!("{}\n{}", text(tool, "input"), text(tool, "output")),
            );
        }
    }
    hits.sort_by_key(|(score, ordinal, _)| std::cmp::Reverse((*score, *ordinal)));
    Ok(V::Array(
        hits.into_iter()
            .take(limit.clamp(1, 12))
            .map(|(_, _, hit)| hit)
            .collect(),
    ))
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
