use super::*;
use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag};
pub fn sidebar(tasks: &V, rev: u64) -> V {
    let mut groups: Vec<((bool, String), Vec<V>)> = vec![];
    let mut hidden = vec![];
    let capabilities = workspace::capabilities().unwrap_or_default();
    for t in rows(tasks) {
        let p = text(t, "workspace");
        let mut v = json!({"id":t["id"],"title":t["title"],"model":t["model"],"workspace":p,"activeRun":t["activeRun"],"sequence":t["sequence"],"updatedAt":t["updatedAt"],"purpose":t["purpose"],"archivedAt":t["archivedAt"],"pageSize":if p.is_empty(){50}else{5}});
        v["viewRevision"] = json!(rev);
        if !p.is_empty() {
            v["workspaceViews"] = capabilities.clone();
            v["workspaceViews"]["preview"] = json!(false)
        }
        if t["purpose"].is_string() {
            hidden.push(v);
            continue;
        }
        let key = (t["archivedAt"].is_number(), p.to_owned());
        if let Some((_, g)) = groups.iter_mut().find(|(k, _)| k == &key) {
            g.push(v)
        } else {
            groups.push((key, vec![v]))
        }
    }
    groups.sort_by_key(|((a, p), _)| (*a, p.is_empty()));
    V::Array(
        groups
            .into_iter()
            .flat_map(|(_, g)| g)
            .chain(hidden)
            .collect(),
    )
}
pub fn preferences(mut v: V) -> V {
    v["accentPalette"] = json!({"blue":"#7899dc","sky":"#78acd7","teal":"#6faeb2","mint":"#7caf91","amber":"#c9a861","orange":"#d8916b","rose":"#d48691","pink":"#cf8fb1","magenta":"#fb0f77","violet":"#9a86d3"});
    v["systemChinese"] = json!(std::env::var("LANG").unwrap_or_default().starts_with("zh"));
    v
}
fn count(n: u64) -> String {
    if n < 1000 {
        return n.to_string();
    }
    let (unit, d) = if n >= 1000000 { ("M", 1e6) } else { ("K", 1e3) };
    format!(
        "{}{unit}",
        format!("{:.1}", n as f64 / d).trim_end_matches(".0")
    )
}
pub fn meter(c: &V, u: Option<&V>) -> V {
    let u = u.unwrap_or(&V::Null);
    let model = rows(&c["providers"])
        .find(|p| p["id"] == c["providerId"])
        .and_then(|p| rows(&p["models"]).find(|m| m["id"] == c["model"]))
        .unwrap_or(&V::Null);
    let win = model["contextWindow"]
        .as_u64()
        .or(c["contextWindow"].as_u64())
        .unwrap_or(32768);
    let out = model["maxOutputTokens"]
        .as_u64()
        .or(c["maxTokens"].as_u64())
        .unwrap_or(8192);
    let tokens = |key: &str, chars: &str| {
        u[key]
            .as_u64()
            .or_else(|| u[chars].as_u64().map(|n| ((n as f64) / 2.5).ceil() as u64))
    };
    let budget = tokens("budgetTokens", "budgetCharacters")
        .unwrap_or(win.saturating_sub(out.min(win / 2) + 4096).max(2000))
        .max(1);
    let used = tokens("usedTokens", "usedCharacters").unwrap_or(0);
    let b = &u["breakdown"];
    let items = [
        ("System prompt", "systemTokens"),
        ("Tools", "toolTokens"),
        ("MCP bridge", "mcpTokens"),
        ("Conversation", "conversationTokens"),
    ]
    .into_iter()
    .filter(|(_, k)| *k != "mcpTokens" || b[*k].as_u64().unwrap_or(0) > 0)
    .map(|(label, k)| json!([label, b[k].as_u64().map(count).unwrap_or("—".into())]))
    .collect::<Vec<_>>();
    json!({"budget":count(budget),"used":count(used),"percent":((used as f64/budget as f64*100.).round() as u64).min(100),"remaining":count(budget.saturating_sub(used)),"window":count(win),"output":count(out),"exact":u["exactTokens"].is_number(),"pending":b.is_null(),"rows":items})
}
pub fn models(c: &V) -> V {
    let mut menu = vec![];
    let mut connections = vec![];
    for p in rows(&c["providers"]) {
        let mut deps = vec![];
        for m in rows(&p["models"]).filter(|m| m["enabled"] != false) {
            let id = m.as_str().unwrap_or(text(m, "id"));
            if id.is_empty() {
                continue;
            }
            deps.push(json!({"id":id,"name":m["name"],"contextWindow":m["contextWindow"],"maxOutputTokens":m["maxOutputTokens"]}))
        }
        if c["providerId"] == p["id"]
            && c["model"].is_string()
            && !deps.iter().any(|d| d["id"] == c["model"])
        {
            deps.insert(0,json!({"id":c["model"],"contextWindow":c["contextWindow"],"maxOutputTokens":c["maxTokens"]}));
        }
        if c["providerId"] == p["id"] {
            for m in &deps {
                menu.push(json!({"name":p["name"],"label":m["name"].as_str().unwrap_or(text(m,"id")),"providerId":p["id"],"model":m["id"],"older":false}))
            }
        }
        let address = text(p, "endpoint")
            .split(['?', '#'])
            .next()
            .unwrap_or_default();
        let address = if address.contains('@') { "" } else { address };
        let logo =
            rows(&serde_json::from_str::<V>(include_str!("catalog.json")).unwrap_or_default())
                .find(|v| v["endpoint"] == address)
                .map(|v| v["logo"].clone())
                .unwrap_or_default();
        connections.push(json!({"id":p["id"],"logo":logo,"name":p["name"],"address":address,"subscription":p["authMode"]=="subscription","deployments":deps}))
    }
    json!({"model":c["model"],"providerId":c["providerId"],"models":menu,"connections":connections,"meter":meter(c,None)})
}
fn append(v: &mut V, k: &str, x: V) {
    if !v[k].is_array() {
        v[k] = json!([])
    }
    v[k].as_array_mut().unwrap().push(x)
}
fn markdown(s: &str) -> Vec<V> {
    let mut stack = vec![json!({"kind":"root"})];
    let mut style = vec![json!({})];
    let mut level = 0;
    for e in Parser::new_ext(
        s,
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS,
    ) {
        match e {
            Event::Start(tag) => {
                let mut next = style.last().unwrap().clone();
                let b = match tag {
                    Tag::Strong => {
                        next["strong"] = json!(true);
                        V::Null
                    }
                    Tag::Emphasis => {
                        next["em"] = json!(true);
                        V::Null
                    }
                    Tag::Strikethrough => {
                        next["del"] = json!(true);
                        V::Null
                    }
                    Tag::Link { dest_url, .. } => {
                        if ["https://", "http://", "shun://task/"]
                            .iter()
                            .any(|a| dest_url.starts_with(a))
                        {
                            next["href"] = json!(dest_url.as_ref())
                        }
                        V::Null
                    }
                    Tag::Heading { level, .. } => json!({"kind":"heading","depth":level as u8}),
                    Tag::BlockQuote(_) => json!({"kind":"quote"}),
                    Tag::CodeBlock(k) => {
                        json!({"kind":"code","text":"","lang":match k{CodeBlockKind::Fenced(l)=>l.to_string(),_=>String::new()}})
                    }
                    Tag::Table(_) => json!({"kind":"table"}),
                    Tag::TableHead | Tag::TableRow => json!({"kind":"row"}),
                    Tag::TableCell => json!({"kind":"cell"}),
                    Tag::List(n) => {
                        level += 1;
                        json!({"kind":"list","level":level-1,"start":n})
                    }
                    Tag::Item => {
                        let p = stack.last().unwrap();
                        let n = p["start"]
                            .as_u64()
                            .map(|n| format!("{}.", n + rows(&p["items"]).count() as u64))
                            .unwrap_or("•".into());
                        json!({"kind":"item","label":n})
                    }
                    Tag::Paragraph => json!({"kind":"paragraph"}),
                    _ => V::Null,
                };
                style.push(next);
                stack.push(b);
            }
            Event::End(_) => {
                style.pop();
                let mut b = stack.pop().unwrap();
                if b.is_null() {
                    continue;
                }
                let p = stack.iter_mut().rev().find(|p| !p.is_null()).unwrap();
                match text(&b, "kind") {
                    "item" => {
                        flush_item(&mut b);
                        append(p, "items", b)
                    }
                    "cell" => append(p, "cells", b["spans"].take()),
                    "row" => append(p, "rows", b["cells"].take()),
                    _ => {
                        if b["kind"] == "list" {
                            level -= 1
                        }
                        flush_item(p);
                        append(p, "children", b)
                    }
                }
            }
            Event::Rule => append(stack.last_mut().unwrap(), "children", json!({"kind":"hr"})),
            Event::TaskListMarker(checked) => {
                if let Some(item) = stack.iter_mut().rev().find(|b| b["kind"] == "item") {
                    item["label"] = json!(if checked { "☑" } else { "☐" })
                }
            }
            _ => {
                let mut span = style.last().unwrap().clone();
                let value = match e {
                    Event::Text(v) => v.to_string(),
                    Event::Code(v) => {
                        span["code"] = json!(true);
                        v.to_string()
                    }
                    Event::SoftBreak | Event::HardBreak => "\n".into(),
                    _ => continue,
                };
                let p = stack.iter_mut().rev().find(|p| !p.is_null()).unwrap();
                if p["kind"] == "code" {
                    if let V::String(s) = &mut p["text"] {
                        s.push_str(&value)
                    }
                } else {
                    if span["code"] == true
                        && p["spans"]
                            .as_array()
                            .and_then(|a| a.last())
                            .is_some_and(|last| {
                                text(last, "text").ends_with(['。', '，', '；', '：', '？', '！'])
                            })
                    {
                        append(p, "spans", json!({"text":" "}));
                    }
                    span["text"] = json!(value);
                    append(p, "spans", span)
                }
            }
        }
    }
    stack.remove(0)["children"]
        .take()
        .as_array()
        .cloned()
        .unwrap_or_default()
}
fn flush_item(p: &mut V) {
    if p["kind"] == "item" && p["spans"].is_array() {
        let x = p["spans"].take();
        append(p, "children", json!({"kind":"paragraph","spans":x}))
    }
}
fn attachments(items: &V, id: &str) -> V {
    if !items.is_array() {
        return V::Null;
    }
    V::Array(
        rows(items)
            .map(|a| {
                if a["kind"] == "image" && a["taskId"] == id && safe(id) && safe(text(a, "id")) {
                    for root in [home(), data(), root().join("service")] {
                        let path = root
                            .join("attachments")
                            .join(id)
                            .join(text(a, "id"))
                            .join("content");
                        if path.is_file() {
                            return json!({"path":path,"width":a["width"],"height":a["height"]});
                        }
                    }
                }
                json!(a["name"].as_str().unwrap_or("Attachment"))
            })
            .collect(),
    )
}
fn arguments(a: &V) -> std::borrow::Cow<'_, V> {
    a["input"]
        .as_str()
        .and_then(|raw| serde_json::from_str(raw).ok())
        .map(std::borrow::Cow::Owned)
        .unwrap_or(std::borrow::Cow::Borrowed(&a["input"]))
}

fn compact_command(command: &str) -> String {
    let segments = command
        .split("&&")
        .flat_map(|s| s.split([';', '\n']))
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let useful = segments.clone().filter(|s| {
        !matches!(
            s.split_whitespace().next(),
            Some("cd" | "rm" | "echo" | "printf" | "set" | "export" | "EOF" | "PY")
        )
    });
    let selected = useful
        .clone()
        .find(|s| {
            [
                "pytest",
                "python -m pytest",
                "python3 -m pytest",
                "npm test",
                "pnpm test",
                "yarn test",
                "node --test",
                "tsc ",
                "npx tsc",
            ]
            .iter()
            .any(|x| s.starts_with(x))
        })
        .or_else(|| {
            useful
                .clone()
                .filter(|s| {
                    matches!(
                        s.split_whitespace().next(),
                        Some(
                            "node"
                                | "python"
                                | "python3"
                                | "npm"
                                | "pnpm"
                                | "yarn"
                                | "git"
                                | "make"
                                | "cargo"
                                | "go"
                        )
                    )
                })
                .last()
        })
        .or_else(|| useful.clone().next())
        .or_else(|| segments.clone().next())
        .unwrap_or_default();
    let short = selected
        .split(" | tail")
        .next()
        .unwrap_or_default()
        .split(" | head")
        .next()
        .unwrap_or_default()
        .trim_end_matches(" 2>&1");
    let line = short.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() > 76 {
        format!("{}…", line.chars().take(75).collect::<String>())
    } else {
        line
    }
}
pub(crate) fn details(a: &V) -> (&str, &str, &str, String) {
    let i = arguments(a);
    let name = text(a, "name");
    let (category, en, zh) = match name {
        "background_start" => ("command", "Start process", "启动进程"),
        "background_output" | "background_read" => ("inspection", "Process output", "进程输出"),
        "background_stop" => ("command", "Stop process", "停止进程"),
        "browser_debug" | "browser_preview_act" => ("preview", "Browser Preview", "浏览器预览"),
        "plugin_tool_search" => ("inspection", "Found tools", "查找工具"),
        "memory_search" => ("inspection", "Searched memory", "检索记忆"),
        "memory_update" => ("change", "Updated memory", "更新记忆"),
        "topic_read" => ("inspection", "Read topic", "读取话题"),
        "topic_update" => ("change", "Updated topic", "更新话题"),
        "history_read_result" => ("inspection", "Read original result", "读取原始结果"),
        "history_search" => ("inspection", "Searched conversation", "检索对话"),
        "assistant_task_read" => ("inspection", "Read task", "查看任务"),
        "write" | "edit" | "apply_patch" => ("change", "Changed", "已修改"),
        "read" | "grep" | "ls" | "find" => ("inspection", "Read", "已读取"),
        "research_fanout" if a["state"] == "running" => {
            ("research", "Researching in parallel", "正在并行研究")
        }
        "research_fanout" => ("research", "Parallel research", "并行研究"),
        "web_read" if a["state"] == "running" => ("research", "Reading web pages", "正在读取网页"),
        "web_search" if a["state"] == "running" => {
            ("research", "Searching the web", "正在搜索网页")
        }
        "web_search" => ("research", "Searched the web", "搜索网页"),
        "web_history_read" => ("research", "Read earlier web evidence", "读取历史网页证据"),
        "web_read" => ("research", "Read web page", "读取网页"),
        "bash" | "run" if a["state"] == "error" => ("command", "Command failed", "命令失败"),
        "bash" | "run" if a["state"] == "running" => ("command", "Running command", "运行命令"),
        "bash" | "run" => ("command", "Command completed", "命令已完成"),
        _ => ("action", "Tool", "工具"),
    };
    let detail = [
        "command",
        "path",
        "pattern",
        "url",
        "query",
        "title",
        "taskId",
        "tool_call_id",
    ]
    .iter()
    .find_map(|k| i[*k].as_str())
    .or_else(|| i["questions"].as_array()?.first()?.as_str())
    .or_else(|| i["urls"].as_array()?.first()?.as_str())
    .or_else(|| i["queries"].as_array()?.first()?.as_str())
    .unwrap_or(if matches!(name, "bash" | "run") {
        ""
    } else {
        name
    })
    .split_whitespace()
    .collect::<Vec<_>>()
    .join(" ")
    .chars()
    .take(320)
    .collect();
    if category == "research" {
        let targets = match name {
            "web_search" => ("query", "queries"),
            "web_read" => ("url", "urls"),
            _ => ("", "questions"),
        };
        let items = i[targets.0]
            .as_str()
            .into_iter()
            .chain(rows(&i[targets.1]).filter_map(V::as_str))
            .collect::<Vec<_>>();
        if items.len() > 1 {
            return (category, en, zh, items.join(" · "));
        }
    }
    (category, en, zh, detail)
}
pub fn tool(v: &V, id: &str, target: &V) -> Result<V> {
    let t = rows(&v["turns"])
        .find(|t| t["id"] == id && t["role"] == "assistant")
        .context("Missing turn")?;
    let a = rows(&t["tools"])
        .chain(rows(&t["timeline"]).map(|e| &e["tool"]))
        .find(|a| a["id"] == *target)
        .context("Missing tool")?;
    let args = arguments(a);
    Ok(json!({"command":args["command"],"state":a["state"],"output":a["output"]}))
}
// Keep incomplete inline markup out of layout until the next chunk.
// Temporary closing marks are for rendering only, never the transcript.
pub fn render_text(src: &str, live: bool) -> Vec<V> {
    if !live {
        return markdown(src);
    }
    let line = src.rsplit('\n').next().unwrap_or("");
    if line.is_empty()
        || src
            .lines()
            .filter(|l| l.trim_start().starts_with("```"))
            .count()
            % 2
            == 1
    {
        return markdown(src);
    }
    let trimmed = line.trim_start();
    let digits = trimmed.trim_end_matches('.');
    if !digits.is_empty() && digits.len() <= 9 && digits.bytes().all(|c| c.is_ascii_digit())
        || matches!(trimmed, "-" | "*" | "**" | "#")
    {
        return markdown(&src[..src.len() - line.len()]);
    }
    if line.matches('`').count() % 2 == 1 && !line.contains(r"\`") {
        return markdown(&format!("{src}`"));
    }
    if !line.contains('`') && !line.contains(r"\*") && line.matches("**").count() % 2 == 1 {
        if src.ends_with("**") {
            return markdown(&src[..src.len() - 2]);
        }
        if src.ends_with('*') {
            return markdown(&format!("{src}*"));
        }
        return markdown(&format!("{src}**"));
    }
    markdown(src)
}

pub fn message(t: &V, id: &str, active: &V) -> V {
    let update = &t["backgroundUpdate"];
    let content = update["text"].as_str().unwrap_or(text(t, "content"));
    let mut blocks = vec![];
    let live = active.is_string() && t["id"] == *active && t["completedAt"].is_null();
    let mut prose = false;
    let mut running = false;
    if update["taskId"].is_null() {
        let timeline = t["timeline"].as_array().is_some_and(|a| !a.is_empty());
        for e in rows(if timeline {
            &t["timeline"]
        } else {
            &t["tools"]
        }) {
            if timeline && e["type"] == "text" {
                blocks.extend(render_text(
                    text(e, "text"),
                    live && rows(&t["timeline"])
                        .next_back()
                        .is_some_and(|last| std::ptr::eq(e, last)),
                ));
                prose = true;
                continue;
            }
            let a = if timeline { &e["tool"] } else { e };
            if !a.is_object() {
                continue;
            }
            running |= a["state"] == "running";
            let (category, en, zh, d) = details(a);
            let summary = if category == "research" && d.chars().count() > 100 {
                format!("{}…", d.chars().take(99).collect::<String>())
            } else if category == "command" {
                compact_command(text(&arguments(a), "command"))
            } else {
                d.clone()
            };
            let child = json!({"id":a["id"],"state":a["state"],"lines":a["fanout"]["lines"],"label":d,"title":en,"titleZh":zh,"shell":category=="command"});
            let category = if category == "command"
                && matches!(
                    d.split_whitespace().next(),
                    Some("rg" | "cat" | "grep" | "head" | "tail" | "ls" | "wc" | "find")
                ) {
                "inspection"
            } else {
                category
            };
            let files = attachments(&a["attachments"], id);
            if let Some(last) = blocks.last_mut()
                && last["kind"] == "activity"
                && last["category"] == category
                && category != "action"
                && (category != "change" || last["tools"][0]["label"] == d)
            {
                let count = last["tools"].as_array().unwrap().len();
                last["tools"].as_array_mut().unwrap().push(child);
                if let Some(items) = last["attachments"].as_array_mut() {
                    items.extend(rows(&files).cloned());
                }
                let failed = rows(&last["tools"])
                    .filter(|t| t["state"] == "error")
                    .count();
                let (title, zh) =
                    if failed > 0 && !rows(&last["tools"]).any(|t| t["state"] == "running") {
                        (
                            format!("{} actions · {failed} failed", count + 1),
                            format!("{} 项操作，{failed} 项失败", count + 1),
                        )
                    } else if category == "inspection" {
                        if a["state"] == "running" {
                            (
                                format!("Reading/searching {} actions", count + 1),
                                format!("正在读取或搜索 {} 项", count + 1),
                            )
                        } else {
                            (
                                format!("Completed {} read/search actions", count + 1),
                                format!("已完成 {} 项读取或搜索", count + 1),
                            )
                        }
                    } else if category == "research" {
                        let active = rows(&last["tools"])
                            .filter(|a| a["state"] == "running")
                            .count();
                        let n = count + 1;
                        if active > 0 {
                            (
                                format!("Researching · {} in progress", active),
                                format!("正在检索 · {} 项进行中", active),
                            )
                        } else {
                            (
                                format!("{} web actions", n),
                                format!("{} 项网页检索与阅读", n),
                            )
                        }
                    } else if category == "command"
                        && rows(&last["tools"]).any(|t| t["state"] == "running")
                    {
                        ("Running commands".into(), "正在运行命令".into())
                    } else {
                        (en.to_string(), zh.to_string())
                    };
                last["title"] = json!(title);
                last["titleZh"] = json!(zh);
                let latest = if category == "inspection" {
                    ""
                } else {
                    &summary
                };
                if category == "research" {
                    last["detail"] = json!(latest);
                    last["detailZh"] = json!(latest);
                    continue;
                }
                last["detail"] = json!(format!("{latest} +{count} more").trim());
                last["detailZh"] = json!(format!("{latest} +{count} 项").trim());
            } else {
                blocks.push(json!({"kind":"activity","title":en,"titleZh":zh,"category":category,"detail":summary,"detailZh":summary,"attachments":files,"tools":[child]}))
            }
        }
    }
    if !prose {
        blocks.extend(render_text(content, live))
    }
    let tail = rows(&t["timeline"])
        .next_back()
        .filter(|e| live && e["type"] == "text")
        .map(|e| text(e, "text"))
        .filter(|tail| !tail.is_empty() && content.ends_with(tail))
        .map(|tail| content.len() - tail.len());
    let waiting = live
        && !running
        && (t["waitingForModel"] == true
            || content.is_empty()
            || rows(&t["timeline"])
                .next_back()
                .is_some_and(|e| e["type"] == "tool"));
    let elapsed = match (t["startedAt"].as_u64(), t["completedAt"].as_u64()) {
        (Some(start), Some(end))
            if t["id"] != *active
                && start > 0
                && t["role"] == "assistant"
                && t["error"] != true =>
        {
            Some(end.saturating_sub(start) / 1000)
        }
        _ => None,
    };
    json!({"elapsedSeconds":elapsed,"live":live,"tail":tail,"id":t["id"],"role":t["role"],"startedAt":t["startedAt"],"content":content,"updateTask":update["taskId"],"blocks":blocks,"attachments":attachments(&t["attachments"],id),"waiting":if waiting{json!("now")}else{V::Null},"phase":if live{t["phase"].clone()}else if t["error"]==true{json!("Request failed")}else{json!("")}})
}

#[test]
fn live_markdown_preserves_the_first_span() {
    for suffix in ["第一", "第一项", "第一项*", "第一项**", "第一项** 后续"] {
        let blocks = render_text(&format!("1. **{suffix}"), true);
        let span = &blocks[0]["items"][0]["children"][0]["spans"][0];
        assert_eq!(span["strong"], true, "{blocks:?}");
        assert!(text(span, "text").starts_with("第一"));
    }
    let t = json!({"id":"active","content":"在输出","role":"assistant"});
    assert!(message(&t, "test", &json!("active"))["waiting"].is_null());
}

#[test]
fn punctuation_before_inline_code_preserves_the_command() {
    for input in ["**说明**。`command`", "**说明**。 `command`"] {
        let blocks = render_text(input, true);
        let spans = blocks[0]["spans"].as_array().unwrap();
        assert_eq!(
            spans.iter().map(|s| text(s, "text")).collect::<String>(),
            "说明。 command"
        );
        assert_eq!(spans.last().unwrap()["text"], "command");
    }
}

#[test]
fn command_summaries_decode_both_journal_formats() {
    for name in ["bash", "run"] {
        for input in [
            json!({"command":"date; echo hello"}),
            json!(r#"{"command":"date; echo hello"}"#),
        ] {
            let tool = json!({"id":"t","state":"done","name":name,"input":input});
            let turn =
                json!({"id":"a","role":"assistant","timeline":[{"type":"tool","tool":tool}]});
            let m = message(&turn, "task", &V::Null);
            assert_eq!(m["blocks"][0]["detail"], "date");
            assert_eq!(m["blocks"][0]["tools"][0]["label"], "date; echo hello");
            let data = self::tool(&json!({"turns":[turn]}), "a", &json!("t")).unwrap();
            assert_eq!(data["command"], "date; echo hello");
        }
    }
    assert_eq!(details(&json!({"name":"bash","input":"{"})).3, "");
    assert_eq!(
        details(&json!({"name":"read","input":r#"{"path":"a.rs"}"#})).3,
        "a.rs"
    );
}

#[test]
fn consecutive_commands_expand_in_order_and_stop_at_prose() {
    let cmd = |id: &str| json!({"type":"tool","tool":{"id":id,"state":"done","name":"bash","input":{"command":format!("curl {id}")},"output":id}});
    let turn = json!({"id":"a","role":"assistant","timeline":[cmd("a"),cmd("b"),cmd("c"),{"type":"text","text":"next"},cmd("d")]});
    let m = message(&turn, "task", &V::Null);
    assert_eq!(m["blocks"][0]["detail"], "curl c +2 more");
    assert_eq!(m["blocks"][0]["tools"][1]["label"], "curl b");
    assert_eq!(m["blocks"][2]["detail"], "curl d");
    assert_eq!(
        tool(&json!({"turns":[turn]}), "a", &json!("b")).unwrap()["output"],
        "b"
    );
}

#[test]
fn search_and_read_show_each_target_and_unfinished_calls() {
    let mut t = json!({"id":"a","role":"assistant","tools":[
        {"id":"x","name":"web_search","state":"running","input":{"queries":["first","second"]}},
        {"id":"y","name":"web_read","state":"done","input":{"url":"https://example.org"}}
    ]});
    let m = message(&t, "task", &V::Null);
    assert_eq!(m["blocks"][0]["tools"][0]["label"], "first · second");
    assert_eq!(m["blocks"][0]["titleZh"], "正在检索 · 1 项进行中");
    t["tools"][0]["state"] = json!("done");
    assert_eq!(
        message(&t, "task", &V::Null)["blocks"][0]["titleZh"],
        "2 项网页检索与阅读"
    );
}

#[test]
fn live_batches_render_the_entire_received_tail_after_tools() {
    for tail in ["好", "好👩‍💻整批显示", "好👩‍💻整批显示，下一批也一样"]
    {
        let turn = json!({"id":"a","role":"assistant","content":format!("先{tail}"),
            "timeline":[{"type":"text","text":"先"},
            {"type":"tool","tool":{"id":"t","state":"done","name":"web_search"}},
            {"type":"text","text":tail}]});
        let view = message(&turn, "task", &json!("a"));
        assert_eq!(view["blocks"][1]["kind"], "activity");
        assert_eq!(view["blocks"][2]["spans"][0]["text"], tail);
    }
}

#[test]
fn progress_resumes_after_tools_until_the_run_finishes() {
    let active = json!("run");
    let mut turn = json!({"id":"run","role":"assistant","startedAt":100,"content":"Checking",
        "timeline":[{"type":"text","text":"Checking"},{"type":"tool","tool":{"id":"t","name":"ls","state":"running"}}]});
    let render = |t: &V| message(t, "task", &active);
    assert_eq!(render(&turn)["live"], true);
    assert!(render(&turn)["waiting"].is_null());
    turn["timeline"][1]["tool"]["state"] = json!("done");
    assert_eq!(render(&turn)["waiting"], "now");
    assert_eq!(message(&turn, "task", &json!("other"))["live"], false);
    turn["timeline"]
        .as_array_mut()
        .unwrap()
        .push(json!({"type":"text","text":"Done"}));
    turn["content"] = json!("CheckingDone");
    assert!(render(&turn)["waiting"].is_null());
    turn["completedAt"] = json!(200);
    assert_eq!(render(&turn)["live"], false);
}

#[test]
fn grouped_commands_preserve_failures_in_any_order() {
    for states in [["done", "error"], ["error", "done"]] {
        let t = json!({"role":"assistant","id":"a","tools":[
            {"id":"a","name":"bash","state":states[0],"input":{"command":"date"}},
            {"id":"b","name":"bash","state":states[1],"input":{"command":"pwd"}}
        ]});
        let group = &message(&t, "id", &V::Null)["blocks"][0];
        assert_eq!(group["title"], "2 actions · 1 failed");
        assert_eq!(group["titleZh"], "2 项操作，1 项失败");
    }
}

#[test]
fn completed_task_duration_uses_recorded_times() {
    let mut turn =
        json!({"id":"run","role":"assistant","content":"ok","startedAt":100,"completedAt":283999});
    assert_eq!(message(&turn, "task", &V::Null)["elapsedSeconds"], 283);
    assert!(message(&turn, "task", &json!("run"))["elapsedSeconds"].is_null());
    turn["error"] = json!(true);
    assert!(message(&turn, "task", &V::Null)["elapsedSeconds"].is_null());
}
