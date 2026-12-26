// Tool definitions stay registered. Only the schemas sent on the personal surface
// are deferred, until an explicit discovery operation requests them.
use super::*;
use std::collections::HashSet;

pub fn register(tools: &mut Vec<V>) {
    tools.push(json!({"type":"function","function":{
        "name":"skill_search",
        "description":"Look up enabled Agent Skills by name or description. Use an empty query to list them. Read the returned SKILL.md before using a Skill.",
        "parameters":{"type":"object","properties":{"query":{"type":"string","maxLength":240},"offset":{"type":"integer","minimum":0}},"required":["query"],"additionalProperties":false}
    }}));
    tools.push(json!({"type":"function","function":{
        "name":"plugin_tool_search",
        "description":"Find enabled tools by English name or capability, including shell commands, file operations, attachments and background processes. Expose matching schemas for this conversation.",
        "parameters":{"type":"object","properties":{"query":{"type":"string","minLength":1,"maxLength":240},"plugin":{"type":"string","maxLength":120},"limit":{"type":"integer","minimum":1,"maximum":5}},"required":["query"],"additionalProperties":false}
    }}));
}

pub fn visible(s: &State, id: &str, personal: bool) -> V {
    let mut all = tools::registry(s.tasks.get(id).unwrap_or(&V::Null), personal);
    if !personal {
        return all;
    }
    let loaded: HashSet<_> = s
        .events
        .get(id)
        .into_iter()
        .flatten()
        .rev()
        .filter(|e| e["payload"]["type"] == "tool-disclosure")
        .flat_map(|e| e["payload"]["names"].as_array().into_iter().flatten())
        .filter_map(V::as_str)
        .collect();
    all.as_array_mut().unwrap().retain(|t| {
        let name = text(&t["function"], "name");
        matches!(
            name,
            "read"
                | "grep"
                | "find"
                | "ls"
                | "bash"
                | "edit"
                | "write"
                | "memory_search"
                | "memory_update"
                | "topic_read"
                | "topic_update"
                | "history_search"
                | "history_read_result"
                | "assistant_task_start"
                | "assistant_task_continue"
                | "assistant_task_update"
                | "assistant_task_read"
                | "web_search"
                | "web_read"
                | "web_history_read"
                | "research_fanout"
                | "skill_search"
                | "plugin_tool_search"
                | "vault_app_store_connect"
                | "vault_website"
        ) || loaded.contains(name)
    });
    all
}

pub fn skills(rows: Vec<V>, args: &V) -> Result<String> {
    let q = text(args, "query").trim().to_lowercase();
    ensure!(q.chars().count() <= 240, "Query too long");
    let offset = args["offset"].as_u64().unwrap_or(0) as usize;
    let mut matches: Vec<_> = rows
        .into_iter()
        .filter(|r| r["enabled"] == true)
        .filter(|r| {
            ["id", "name", "description"]
                .iter()
                .any(|k| text(r, k).to_lowercase().contains(&q))
        })
        .collect();
    matches.sort_by_key(|r| text(r, "name").to_lowercase() != q);
    let total = matches.len();
    let page = matches.into_iter().skip(offset).take(8).collect::<Vec<_>>();
    let end = offset.saturating_add(page.len());
    Ok(json!({"skills":page,"total":total,"nextOffset":(end<total).then_some(end)}).to_string())
}
#[test]
fn personal_skill_lookup_only_includes_enabled_matches() -> Result<()> {
    let rows = vec![
        json!({"enabled":true,"name":"notes","description":"meeting minutes"}),
        json!({"enabled":false,"name":"meeting"}),
    ];
    let hits: V = serde_json::from_str(&skills(rows, &json!({"query":"Meeting"}))?)?;
    assert_eq!(hits["total"], 1);
    assert_eq!(hits["skills"][0]["name"], "notes");
    Ok(())
}

fn rank<'a>(all: &'a V, query: &str, limit: usize) -> Vec<&'a V> {
    let phrase = query.trim().to_lowercase();
    let terms = phrase
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() > 1)
        .collect::<Vec<_>>();
    let mut hits = vec![];
    for tool in all.as_array().unwrap() {
        let f = &tool["function"];
        let name = text(f, "name");
        if name == "plugin_tool_search" {
            continue;
        }
        let description = text(f, "description").to_lowercase();
        let mut score = if name.contains(&phrase) { 20 } else { 0 };
        for &term in &terms {
            if name.contains(term) {
                score += 8
            }
            if description.contains(term) {
                score += 3
            }
            if "shun-product shun".contains(term) {
                score += 2
            }
        }
        if score >= 3 {
            hits.push((std::cmp::Reverse(score), name, f))
        }
    }
    hits.sort_by_key(|(score, name, _)| (*score, *name));
    hits.into_iter().take(limit).map(|(_, _, f)| f).collect()
}

pub fn search(s: &mut State, id: &str, all: &V, args: &V) -> Result<String> {
    let query = text(args, "query").trim();
    let limit = args["limit"].as_u64().unwrap_or(3);
    let owner = text(args, "plugin")
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect::<String>();
    ensure!(
        (1..=240).contains(&query.chars().count())
            && (1..=5).contains(&limit)
            && text(args, "plugin").chars().count() <= 120,
        "Invalid discovery arguments"
    );
    let mut hits = rank(all, query, all.as_array().unwrap().len());
    if owner == "browserpreview" {
        hits.retain(|f| matches!(text(f, "name"), "browser_debug" | "browser_preview_act"));
    }
    hits.truncate(limit as usize);
    if hits.is_empty()
        || !matches!(
            owner.as_str(),
            "" | "shun" | "shunproduct" | "browserpreview"
        )
    {
        return Ok("No matching enabled tools. Try another name or capability.".into());
    }
    let current = visible(s, id, true);
    let added = hits
        .iter()
        .map(|f| text(f, "name"))
        .filter(|name| {
            !current
                .as_array()
                .unwrap()
                .iter()
                .any(|t| t["function"]["name"] == *name)
        })
        .collect::<Vec<_>>();
    let mut lines = if added.is_empty() {
        vec!["Matching tools were already active.".to_owned()]
    } else {
        s.event(id, json!({"type":"tool-disclosure","names":added}))?;
        vec![format!("Loaded exact tools: {}", added.join(", "))]
    };
    for f in hits {
        lines.push(format!(
            "{} — {} [Shun]",
            text(f, "name"),
            text(f, "description")
        ))
    }
    Ok(lines.join("\n"))
}
