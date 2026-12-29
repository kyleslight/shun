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
// Split only prose. Keep the source bytes and typography intact for selection and copy.
fn append_prose(parent: &mut V, mut style: V, value: &str) {
    let mut rest = value;
    if style["code"] != true && style["href"].is_null() {
        let mut start = 0;
        while let Some(index) = rest[start..].find("http") {
            let at = start + index;
            let tail = &rest[at..];
            start = at + 4;
            if !tail.starts_with("https://") && !tail.starts_with("http://") {
                continue;
            }
            let mut depth = 0;
            let end = tail.find(|c: char| match c {
                '(' => { depth += 1; false }
                ')' if depth > 0 => { depth -= 1; false }
                _ => c.is_whitespace() || "。，、；：？！【】《》“”‘’（）「」<>\\\")]`".contains(c),
            }).unwrap_or(tail.len());
            let url = tail[..end].trim_end_matches(['.', ',', ':', ';', '!', '?', '\'']);
            let Ok(uri) = url.parse::<tokio_tungstenite::tungstenite::http::Uri>() else { continue };
            if uri.host().is_none() || uri.authority().is_some_and(|a| a.as_str().contains('@')) {
                continue;
            }
            if at > 0 {
                style["text"] = json!(&rest[..at]);
                append(parent, "spans", style.clone());
            }
            let mut link = style.clone();
            link["href"] = json!(url);
            link["text"] = json!(url);
            append(parent, "spans", link);
            rest = &tail[url.len()..];
            start = 0;
        }
    }
    if !rest.is_empty() {
        style["text"] = json!(rest);
        append(parent, "spans", style);
    }
}

#[test]
fn bare_web_addresses_retain_their_boundaries_and_text() {
    let source = "据百科（https://example.org/wiki/A_B）：另见 (http://example.net/a(b)?q=1&n=2#top)。";
    let block = &markdown(source)[0];
    let spans = block["spans"].as_array().unwrap();
    assert_eq!(spans.iter().map(|s| text(s, "text")).collect::<String>(), source);
    let links: Vec<_> = spans.iter().filter_map(|s| s["href"].as_str()).collect();
    assert_eq!(links, ["https://example.org/wiki/A_B", "http://example.net/a(b)?q=1&n=2#top"]);
    let block = &markdown("`https://example.org` [文档](https://example.net)")[0];
    assert!(block["spans"][0]["href"].is_null());
    assert_eq!(block["spans"][2]["href"], "https://example.net");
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
                        if dest_url.strip_prefix("shun://task/").is_some_and(safe) || ["https://", "http://"]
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
                    append_prose(p, span, &value);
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
                    if let Some(path) = media::content(id, text(a, "id")) {
                        let mut card = json!({"path":path,"width":a["width"],"height":a["height"]});
                        if (a["width"].as_u64().unwrap_or(0) == 0
                            || a["height"].as_u64().unwrap_or(0) == 0)
                            && let Some((w, h)) = media::dimensions(&path)
                        {
                            card["width"] = json!(w);
                            card["height"] = json!(h);
                        }
                        return card;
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
// Project only user-facing targets. Tool output, shell text and IDs stay in task details.
pub(crate) fn chat_progress(a: &V) -> V {
    let input = arguments(a);
    let live = a["state"] == "running";
    let mut args = json!({});
    let lines = &a["fanout"]["lines"];
    let total = rows(lines).count();
    let done = rows(lines).filter(|l| l["state"] == "done").count();
    let failed = rows(lines).filter(|l| l["state"] == "failed").count();
    if total > 1 {
        args["progressCount"] = json!(format!("{}/{}", done + failed, total));
    }
    if matches!(text(a, "state"), "error" | "cancelled") || failed > 0 && !live && done == 0 {
        return json!({});
    }
    let name = text(a, "name");
    if live {
        let label = text(&input, "progressLabel").trim();
        if (4..=80).contains(&label.chars().count())
            && !label.contains(['/', '\\', '`', '$', '|', ';', '=', '@', '{', '}'])
            && !label.chars().any(char::is_control)
            && !label.eq_ignore_ascii_case("running a command")
            && label != "正在执行命令"
            && label != text(&input, "command").trim()
        {
            args["progressZh"] = json!(label);
            args["progressEn"] = json!(label);
            return args;
        }
    }
    let first = |key: &str, list: &str| {
        input[key]
            .as_str()
            .or_else(|| input[list].get(0)?.as_str())
            .unwrap_or("")
    };
    let file = text(&input, "path")
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("");
    let output = if name.starts_with("assistant_task_") && !live {
        serde_json::from_str::<V>(text(a, "output")).unwrap_or_default()
    } else {
        V::Null
    };
    let goal = input["title"]
        .as_str()
        .or_else(|| input["expectedGoal"].as_str())
        .or_else(|| output["goal"].as_str())
        .unwrap_or("");
    let (running, finished, target) = match name {
        "vault_app_store_connect" => (("Connecting to","正在连接"),("Connected to","已连接"),"App Store Connect"),
        "vault_github_account" => (("Verifying account", "正在核对账号"), ("Verified account", "已核对账号"), "GitHub"),
        "web_search" => (
            ("Searching for", "正在搜索"),
            ("Searched for", "已搜索"),
            input["task_depth_reason"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| first("query", "queries")),
        ),
        "web_read" => {
            let host = rows(lines)
                .find(|l| l["state"] == "running")
                .and_then(|l| l["question"].as_str())
                .filter(|q| q.starts_with("https://") || q.starts_with("http://"))
                .unwrap_or_else(|| first("url", "urls"))
                .parse::<tokio_tungstenite::tungstenite::http::Uri>()
                .ok()
                .and_then(|u| u.host().map(|h| h.trim_start_matches("www.").to_owned()))
                .unwrap_or_default();
            if live && text(&input, "task_depth_reason").chars().any(|c| ('一'..='鿿').contains(&c)) {
                args["progressZh"] = json!("正在查看");
                args["progressEn"] = json!("正在查看 ");
                args["progressTarget"] = json!(host);
                return args;
            }
            args["progressTarget"] = json!(host);
            (("Opening", "正在打开网页"), ("Checked", "已查看网页"), "")
        }
        "research_fanout" => (
            ("Looking into", "正在查证"),
            ("Checked", "已查过"),
            first("question", "questions"),
        ),
        "assistant_task_read" => (
            ("Checking task progress", "正在查看任务进度"),
            ("Checked task progress", "已查看任务进度"),
            goal,
        ),
        "assistant_task_start" | "assistant_task_continue" | "assistant_task_update" => (
            ("Sending your request", "正在转交你的要求"),
            ("Request delivered", "已转交你的要求"),
            goal,
        ),
        "attachment_view" | "attachment_read" => (
            ("Looking at your attachment", "正在查看你的附件"),
            ("Reviewed your attachment", "已查看你的附件"),
            file,
        ),
        "memory_search" | "history_search" => (
            ("Searching our conversation", "正在翻找之前的对话"),
            ("Searched our conversation", "已查过之前的对话"),
            text(&input, "query"),
        ),
        "read" | "read_pdf" => (("Reading", "正在阅读文件"), ("Read", "已读文件"), file),
        "grep" | "find" | "search" => (
            ("Searching files", "正在搜索文件"),
            ("Searched files", "已搜索文件"),
            file,
        ),
        "edit" | "write" | "apply_patch" => {
            (("Editing", "正在修改文件"), ("Edited", "已修改文件"), file)
        }
        _ => return args,
    };
    let (en, mut zh) = if live { running } else { finished };
    if name == "web_search" && target.starts_with(['查', '搜', '核']) {
        zh = if live { "正在" } else { "已" };
    }
    args["progressEn"] = json!(en);
    args["progressZh"] = json!(zh);
    if !target.is_empty() {
        args["progressTarget"] = json!(
            target
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .take(80)
                .collect::<String>()
        );
    }
    args
}

#[test]
fn intermediate_failures_are_not_chat_progress() {
    for state in ["cancelled", "error"] {
        assert_eq!(chat_progress(&json!({"name":"web_read","state":state})), json!({}));
    }
    assert_eq!(chat_progress(&json!({"name":"web_search","state":"done",
        "fanout":{"lines":[{"state":"failed"}]}})), json!({}));
}

#[test]
fn show_the_purpose_of_a_live_action_without_replaying_commands() {
    for name in ["bash", "run", "assistant_task_read"] {
        let mut tool = json!({"name":name,"state":"running","input":{
            "command":"private", "progressLabel":"正在核对内测组成员"
        }});
        let progress = chat_progress(&tool);
        assert_eq!(progress["progressEn"], "正在核对内测组成员");
        assert!(!progress.to_string().contains("private"));
        tool["state"] = json!("done");
        assert_ne!(chat_progress(&tool)["progressZh"], "正在核对内测组成员");
    }
    for label in ["", "Running a command", "cat /private/file", "abc\ndefgh"] {
        assert_eq!(chat_progress(&json!({"name":"bash","state":"running","input":{
            "command":"private","progressLabel":label}})), json!({}));
    }
}

#[test]
fn chat_progress_names_the_source_without_exposing_the_request() {
    let p = chat_progress(
        &json!({"name":"web_read","state":"running","input":{"urls":["https://www.example.org/path?private"]},"fanout":{"lines":[{"state":"done"},{"state":"running"}]}}),
    );
    assert_eq!(p["progressTarget"], "example.org");
    assert_eq!(p["progressCount"], "1/2");
    let search = chat_progress(
        &json!({"name":"web_search","state":"running","input":{"task_depth_reason":"周六去海边的公交路线","query":"site:example.org timetable"}}),
    );
    assert_eq!(search["progressTarget"], "周六去海边的公交路线");
    let p = chat_progress(
        &json!({"name":"assistant_task_read","state":"done","input":{"taskId":"private"},"output":"{\"goal\":\"播放器封面\"}"}),
    );
    assert_eq!(p["progressTarget"], "播放器封面");
    assert!(!p.to_string().contains("private"));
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
        "assistant_task_progress" => ("inspection", "Share progress", "同步进展"),
        "assistant_task_report" => ("inspection", "Report result", "提交结果"),
        "assistant_task_start" => ("inspection", "Start task", "委派任务"),
        "assistant_task_continue" => ("inspection", "Continue task", "继续任务"),
        "assistant_task_update" => ("inspection", "Update task", "更新任务"),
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

#[cfg(test)]
fn message(t: &V, id: &str, active: &V) -> V {
    desktop_message(t, id, active, false)
}

// Older delegated updates bundled the goal, summary and evidence in one string.
pub(crate) fn chat_update(body: &str) -> std::borrow::Cow<'_, str> {
    let Some((heading, rest)) = body.split_once("\n\n") else {
        return body.into();
    };
    let Some((_, status)) = heading.rsplit_once(" · ") else {
        return body.into();
    };
    let summary = rest.split("\n\n").next().unwrap_or_default().trim();
    if summary.is_empty() {
        return body.into();
    }
    match status {
        "Task reports completion" | "子任务报告完成" => summary.into(),
        "Partially complete" | "Blocked" | "部分完成" | "遇到阻碍" => {
            for marker in ["\n\nRemaining work\n\n", "\n\n未完成／待决定\n\n"] {
                if let Some((_, remaining)) = rest.split_once(marker) {
                    return format!("{summary}\n\n{remaining}").into();
                }
            }
            body.into()
        }
        _ => body.into(),
    }
}

#[test]
fn past_reports_keep_open_decisions_and_skip_internal_evidence() {
    assert_eq!(
        chat_update("goal · Task reports completion\n\nReady.\n\nlog"),
        "Ready."
    );
    assert_eq!(
        chat_update("goal · 部分完成\n\n已构建。\n\nlog\n\n未完成／待决定\n\n需要账号。"),
        "已构建。\n\n需要账号。"
    );
    assert_eq!(chat_update("News\n\nDetails"), "News\n\nDetails");
}

pub(crate) fn reaction_reply(t: &V, id: &str, active: &V) -> Option<V> {
    if t["role"] != "assistant"
        || t["error"] == true
        || !t["backgroundUpdate"].is_null()
        || (active.is_string() && t["id"] == *active && t["completedAt"].is_null() && !text(t, "content").contains('\n'))
    {
        return None;
    }
    let content = text(t, "content");
    let emoji = content.lines().next()?.trim_end();
    if !matches!(emoji, "👍" | "🙏" | "❤️" | "🩷" | "🎉" | "👀" | "😂") {
        return None;
    }
    let mut answer = t.clone();
    answer["content"] = json!(content.strip_prefix(emoji)?.trim_start());
    if let Some(entry) = answer["timeline"]
        .as_array_mut()
        .and_then(|timeline| timeline.iter_mut().find(|e| e["type"] == "text"))
    {
        entry["text"] = json!(text(entry, "text").strip_prefix(emoji)?.trim_start());
    }
    let mut message = desktop_message(&answer, id, active, true);
    message["reaction"] = json!(emoji);
    Some(message)
}

#[test]
fn chat_reaction_keeps_prose_and_hides_uncommitted_text() {
    let t = json!({"id":"r","role":"assistant","content":"🙏\n太好了！","timeline":[{"type":"text","text":"🙏\n太好了！"}]});
    let live = reaction_reply(&t, "personal", &json!("r")).unwrap();
    assert_eq!(live["reaction"], "🙏");
    assert_eq!(live["content"], "");
    assert!(reaction_reply(&json!({"id":"r","role":"assistant","content":"🙏"}), "personal", &json!("r")).is_none());
    let m = reaction_reply(&t, "personal", &V::Null).unwrap();
    assert_eq!(m["reaction"], "🙏");
    assert_eq!(m["content"], "太好了！");
    assert!(!m["blocks"].to_string().contains("🙏"));
}

fn published_page(link: &str) -> Option<&str> {
    let host = link.strip_prefix("https://")?.split(['/', '?', '#']).next()?;
    let name = host.strip_suffix(".shunagent.site")?;
    (!name.is_empty() && name != "sites-api" && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')).then_some(host)
}

fn rich_cards(blocks: &mut Vec<V>, chat: bool) -> Vec<V> {
    let mut cards = Vec::new();
    blocks.retain_mut(|block| {
        if chat && block["kind"] == "code" {
            let svg = text(block, "text").trim();
            if svg.len() <= 256000 && (svg.starts_with("<svg ") || svg.starts_with("<svg>")) && svg.ends_with("</svg>") {
                cards.push(json!({"svg":svg}));
                return false;
            }
        }
        if let Some(spans) = block.get_mut("spans").and_then(V::as_array_mut) {
            spans.retain_mut(|span| {
                let link = text(span, "href");
                let Some(host) = published_page(link) else { return true };
                let label = text(span, "text");
                if !cards.iter().any(|c| c["url"] == link) {
                    cards.push(json!({"url":link,"host":host,"title":if label == link { host } else { label }}));
                }
                label != link
            });
            return !spans.is_empty();
        }
        true
    });
    cards
}

#[test]
fn chat_delivers_drawings_and_published_pages() {
    let view = desktop_message(&json!({"role":"assistant","content":"[Demo](https://demo.shunagent.site/)\n\n```svg\n<svg></svg>\n```"}), "chat", &V::Null, true);
    assert_eq!(view["richCards"][0]["title"], "Demo");
    assert_eq!(view["richCards"][1]["svg"], "<svg></svg>");
    assert!(published_page("https://demo.shunagent.site.example.com/").is_none());
    assert!(is_document("/tmp/image.svg"));
}

fn is_document(path: &str) -> bool {
    let target = Path::new(path);
    target.is_absolute() && !path.starts_with("//") && matches!(target.extension().unwrap_or_default().to_ascii_lowercase().to_str(),
        Some("pptx"|"ppt"|"key"|"docx"|"doc"|"xlsx"|"xls"|"pdf"|"csv"|"pages"|"numbers"|"zip"|"txt"|"md"|"rtf"|"svg"|"png"|"jpg"|"jpeg"|"mp4"|"mov"|"m4v"|"webm"|"webp"|"wav"|"mp3"|"m4a"|"flac"|"aac"|"ogg"))
}

// Older reports often used bare paths followed immediately by Chinese punctuation.
pub(crate) fn document_markup(src: &str) -> std::borrow::Cow<'_, str> {
    use std::borrow::Cow;
    if !src.contains('/') { return Cow::Borrowed(src); }
    let mut out = String::new();
    let mut cursor = 0;
    let mut literal = false;
    for (event, range) in Parser::new(src).into_offset_iter() {
        match event {
            Event::Start(Tag::CodeBlock(_) | Tag::Link { .. } | Tag::Image { .. }) => literal = true,
            Event::End(_) => literal = false,
            Event::Text(_) if !literal => {
                for (offset, _) in src[range.clone()].match_indices('/') {
                    let begin = range.start + offset;
                    let rest = &src[begin..range.end];
                    if begin < cursor || !["/Users/", "/Volumes/", "/home/", "/tmp/"].iter().any(|p| rest.starts_with(p))
                        || src[..begin].ends_with("://")
                        || src[..begin].chars().next_back().is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, '/'|'_'|'.'|'-')) { continue }
                    let candidate = rest.split(['，','。','；','、','（','）','\n','`','”','」','》','<','>','"']).next().unwrap_or("");
                    let end = candidate.char_indices().filter(|(_, c)| c.is_whitespace() || matches!(c, ','|';'|'!'|'?'|')'|']'|'.'))
                        .map(|(i,_)| i).chain(std::iter::once(candidate.len()))
                        .find(|&i| is_document(&candidate[..i]));
                    if let Some(len) = end {
                        out.push_str(&src[cursor..begin]);
                        out.push('`');
                        out.push_str(&candidate[..len]);
                        out.push('`');
                        cursor = begin + len;
                    }
                }
            }
            _ => {}
        }
    }
    if cursor == 0 { return Cow::Borrowed(src); }
    out.push_str(&src[cursor..]);
    Cow::Owned(out)
}

pub(crate) fn reported_documents(src: &str) -> Vec<String> {
    let mut files = vec![];
    delivery_text(src, &mut files, false);
    files
}

#[test]
fn plain_document_paths_survive_chinese_size_annotations() {
    let src = "已生成：/Users/me/Desktop/出师表.docx（39,110 字节）。";
    let turn = json!({"role":"assistant","backgroundUpdate":{"taskId":"child","text":src}});
    let view = desktop_message(&turn,"chat",&V::Null,true);
    assert_eq!(view["documents"],json!(["/Users/me/Desktop/出师表.docx"]));
    assert!(!view["blocks"].to_string().contains("/Users/"));
    assert_eq!(reported_documents(src), ["/Users/me/Desktop/出师表.docx"]);
    assert_eq!(document_markup(src), "已生成：`/Users/me/Desktop/出师表.docx`（39,110 字节）。");
    assert_eq!(reported_documents("文件 /Users/me/季度 报告.DOCX。"), ["/Users/me/季度 报告.DOCX"]);
    assert!(reported_documents("https://example.com/Users/me/a.docx\n\n```\n/Users/me/a.docx\n```").is_empty());
}

// Project file handoffs separately without changing the stored message or copy source.
fn delivery_text<'a>(src: &'a str, files: &mut Vec<String>, compact: bool) -> std::borrow::Cow<'a, str> {
    use std::borrow::Cow;
    if !src.contains('/') { return Cow::Borrowed(src); }
    let markup = document_markup(src);
    let original = src;
    let src = markup.as_ref();
    let mut cleaned = String::new();
    let mut start = 0;
    for (event, range) in Parser::new(src).into_offset_iter() {
        let value = match event {
            Event::Code(value) => value,
            Event::Start(Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. }) => dest_url,
            _ => continue,
        };
        let path = value.strip_prefix("file://").unwrap_or(&value);
        if !is_document(path) {
            continue;
        }
        if !files.iter().any(|p| p == path) { files.push(path.to_owned()); }
        if compact && range.start >= start {
            cleaned.push_str(&src[start..range.start]);
            start = range.end;
        }
    }
    if start == 0 { return Cow::Borrowed(original); }
    cleaned.push_str(&src[start..]);
    Cow::Owned(cleaned.replace("：（","（").replace("，文件可直接打开检查：。","。").replace("文件路径：。","").replace("：。","。")
        .trim().trim_end_matches(['：', ':']).to_string())
}

#[test]
fn handoff_is_a_separate_document_and_code_stays_literal() {
    let mut files = Vec::new();
    let body = delivery_text("已完成，文件可直接打开检查：`/tmp/公司 计划.pptx`。数据已核实。", &mut files, true);
    assert_eq!(body, "已完成。数据已核实。");
    assert_eq!(files, ["/tmp/公司 计划.pptx"]);
    assert_eq!(delivery_text("打开 `main.rs` 和 [原文](https://example.org/x.pdf)", &mut files, true),
        "打开 `main.rs` 和 [原文](https://example.org/x.pdf)");
    assert_eq!(files.len(), 1);
}

pub fn desktop_message(t: &V, id: &str, active: &V, personal: bool) -> V {
    let update = &t["backgroundUpdate"];
    let summary = update["text"].as_str().map(chat_update);
    let content = summary.as_deref().unwrap_or(text(t, "content"));
    let (quote, content) = if personal && t["role"] == "user"
        && let Some((prefix, body)) = content.split_once("\n\n")
        && prefix.starts_with("> ")
        && prefix.lines().all(|line| line.starts_with("> ") || line == ">")
    {
        let preview = prefix.lines().flat_map(|line| line[1..].split_whitespace())
            .collect::<Vec<_>>().join(" ").replace('`', "");
        (Some(preview), body)
    } else {
        (None, content)
    };
    let mut blocks = vec![];
    let live = active.is_string() && t["id"] == *active && t["completedAt"].is_null();
    // A tool boundary commits the preceding chat bubble. Keep the unfinished
    // text out of layout, selection and copy until the next boundary or completion.
    let mut documents = vec![];
    let handoff = !live && t["role"] == "assistant" && t["error"] != true;
    let typing = personal && live && t["role"] == "assistant" && update["taskId"].is_null();
    let committed = if typing {
        t["timeline"]
            .as_array()
            .and_then(|events| events.iter().rposition(|e| e["type"] == "tool"))
            .map_or_else(|| usize::from(t["openingReady"] == true), |last| last + 1)
    } else {
        usize::MAX
    };
    let mut visible = String::new();
    let mut omitted = false;
    let mut prose = false;
    let mut running = false;
    if update["taskId"].is_null() {
        let timeline = t["timeline"].as_array().is_some_and(|a| !a.is_empty());
        for (index, e) in rows(if timeline {
            &t["timeline"]
        } else {
            &t["tools"]
        })
        .take(committed)
        .enumerate()
        {
            if timeline && e["type"] == "text" {
                // Preserve the opening and final answer. The task transcript
                // keeps the narration between consecutive actions.
                if personal && index > 0 && t["timeline"][index - 1]["type"] == "tool"
                    && t["timeline"][index + 1]["type"] == "tool"
                    && !text(e, "text").contains("shun://task/") {
                    omitted = true;
                    continue;
                }
                if personal {
                    visible.push_str(text(e, "text"));
                }
                let part = text(e, "text");
                let shown = if handoff { delivery_text(part, &mut documents, personal) } else { part.into() };
                blocks.extend(render_text(
                    &shown,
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
            let child = json!({"progress":typing.then(||chat_progress(a)),"id":a["id"],"state":a["state"],"lines":a["fanout"]["lines"],"label":d,"title":en,"titleZh":zh,"shell":category=="command"});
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
    let content = if typing || omitted { visible.as_str() } else { content };
    if !prose && !typing {
        let shown = if handoff { delivery_text(content, &mut documents, personal) } else { content.into() };
        blocks.extend(render_text(&shown, live))
    }
    let mut cards = Vec::new();
    if t["role"] == "assistant" && (!live || typing) && content.contains("shun://task/") {
        for block in &mut blocks {
            extract_tasks(block, &mut cards);
        }
        blocks.retain(|b| b["spans"].as_array().is_none_or(|a| !a.is_empty()));
    }
    if personal
        && (!live || typing)
        && t["role"] == "assistant"
        && t["error"] != true
        && update["taskId"].is_null()
    {
        let receipts = rows(&t["timeline"])
            .map(|e| &e["tool"])
            .chain(rows(&t["tools"]))
            .filter_map(|tool| {
                if tool["state"] != "done"
                    || !matches!(
                        text(tool, "name"),
                        "assistant_task_start" | "assistant_task_continue"
                    )
                {
                    return None;
                }
                let result: V = serde_json::from_str(text(tool, "output")).ok()?;
                let target = text(&result, "taskId");
                (safe(target) && target != id && result["url"] == format!("shun://task/{target}"))
                    .then(|| target.to_owned())
            });
        for target in receipts {
            if !cards.contains(&target) {
                cards.push(target);
            }
        }
    }
    let tail = rows(&t["timeline"])
        .next_back()
        .filter(|e| live && !typing && e["type"] == "text")
        .map(|e| text(e, "text"))
        .filter(|tail| !tail.is_empty() && content.ends_with(tail))
        .map(|tail| content.len() - tail.len());
    let writing = rows(&t["timeline"]).skip(committed).any(|e| {
        e["type"] == "text" && !text(e, "text").trim().is_empty()
    });
    let waiting = if typing {
        content.trim().is_empty() || writing
    } else {
        live
            && !running
            && (t["waitingForModel"] == true
                || content.is_empty()
                || rows(&t["timeline"])
                    .next_back()
                    .is_some_and(|e| e["type"] == "tool"))
    };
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
    let rich = if handoff { rich_cards(&mut blocks, personal) } else { vec![] };
    json!({"richCards":rich,"documents":documents,"quote":quote,"requestSent":t["requestSent"]==true,"taskCards":cards,"error":t["error"],"elapsedSeconds":elapsed,"live":live,"tail":tail,"id":t["id"],"role":t["role"],"startedAt":t["startedAt"],"content":content,"updateTask":update["taskId"],"blocks":blocks,"attachments":attachments(&t["attachments"],id),"waiting":if waiting{json!("now")}else{V::Null},"phase":if live{t["phase"].clone()}else if t["error"]==true{json!("Request failed")}else{json!("")}})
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

fn extract_tasks(block: &mut V, cards: &mut Vec<String>) {
    const PREFIX: &str = "shun://task/";
    for key in ["children", "items", "rows"] {
        if let Some(children) = block.get_mut(key).and_then(V::as_array_mut) {
            for child in children {
                extract_tasks(child, cards);
            }
        }
    }
    let Some(spans) = block.get_mut("spans").and_then(V::as_array_mut) else {
        return;
    };
    let mut remember = |id: &str| {
        if !cards.iter().any(|v| v == id) {
            cards.push(id.to_owned());
        }
    };
    for mut span in std::mem::take(spans) {
        let value = text(&span, "text");
        if let Some(url) = span["href"].as_str() {
            if let Some(id) = url.strip_prefix(PREFIX).filter(|id| safe(id)) {
                remember(id);
                if value == url {
                    span["text"] = json!("↗");
                }
            }
            spans.push(span);
            continue;
        }
        let mut start = 0;
        for (left, _) in value.match_indices(PREFIX) {
            let tail = &value[left + PREFIX.len()..];
            let len = tail.bytes().take_while(|b| b.is_ascii_alphanumeric() || b"-_".contains(b)).count();
            let id = &tail[..len];
            let right = left + PREFIX.len() + len;
            if !safe(id) || tail[len..].starts_with(['/', '?', '#'])
                || (span["code"] == true && (left != 0 || right != value.len())) {
                continue;
            }
            remember(id);
            if start < left {
                let mut before = span.clone();
                before["text"] = json!(&value[start..left]);
                spans.push(before);
            }
            spans.push(json!({"text":"↗","href":&value[left..right]}));
            start = right;
        }
        if start == 0 {
            spans.push(span);
        } else if start < value.len() {
            span["text"] = json!(&value[start..]);
            spans.push(span);
        }
    }
}

#[test]
fn task_cards_in_history() {
    let turn = json!({"role":"assistant","content":"已交给任务（shun://task/abc-123）：处理。 shun://task/abc-123\n\n[打开](shun://task/other)\n\n```\nshun://task/sample\n```"});
    let view = message(&turn, "here", &V::Null);
    assert_eq!(view["taskCards"], json!(["abc-123", "other"]));
    assert_eq!(view["blocks"][0]["spans"][1]["href"], "shun://task/abc-123");
    assert_eq!(view["blocks"][1]["spans"][0]["text"], "打开");
    assert_eq!(view["content"], turn["content"]);
}

#[test]
fn personal_chat_releases_whole_bubbles_and_keeps_task_streaming() {
    let mut t = json!({"role":"assistant","id":"r","content":"我查","timeline":[{"type":"text","text":"我查"}]});
    let active = json!("r");
    let render = |t: &V| desktop_message(t, "chat", &active, true);
    assert_eq!(render(&t)["waiting"], "now");
    assert_eq!(render(&t)["blocks"], json!([]));
    assert_eq!(render(&t)["content"], "");
    assert_eq!(message(&t, "project", &active)["content"], "我查");
    t["timeline"] = json!([{"type":"text","text":"我查一下。"},{"type":"tool","tool":{"id":"a","name":"read","state":"done"}},{"type":"text","text":"结"}]);
    t["content"] = json!("我查一下。结");
    let view = render(&t);
    assert_eq!(view["content"], "我查一下。");
    assert_eq!(view["blocks"].as_array().unwrap().len(), 2);
    assert_eq!(view["waiting"], "now");
    assert!(view["tail"].is_null());
    t["timeline"][2]["text"] = json!("结果出来了。");
    t["content"] = json!("我查一下。结果出来了。");
    t["completedAt"] = json!(123);
    assert_eq!(render(&t)["blocks"][2]["spans"][0]["text"], "结果出来了。");
    assert!(render(&t)["waiting"].is_null());
}

#[test]
fn personal_handoff_links_a_successful_receipt_once() {
    let receipt = json!({"taskId":"project-1","url":"shun://task/project-1"});
    let mut t = json!({"id":"a","role":"assistant","content":"已转交","tools":[{"state":"done","name":"assistant_task_continue","output":receipt.to_string()}]});
    let cards = |turn: &V| desktop_message(turn, "personal", &V::Null, true)["taskCards"].clone();
    assert_eq!(cards(&t), json!(["project-1"]));
    t["content"] = json!("已转交 shun://task/project-1");
    assert_eq!(cards(&t), json!(["project-1"]));
    t["content"] = json!("已转交");
    t["tools"][0]["state"] = json!("error");
    assert_eq!(cards(&t), json!([]));
    t["tools"][0]["state"] = json!("done");
    t["content"] = json!("另一个任务 shun://task/project-2");
    assert_eq!(cards(&t), json!(["project-2", "project-1"]));
}

#[test]
fn personal_quotes_preserve_the_original_and_separate_the_answer() {
    let turn = json!({"role":"user","content":"> hello\n> \n> `world`\n\nreply"});
    let view = desktop_message(&turn, "chat", &V::Null, true);
    assert_eq!(view["quote"], "hello world");
    assert_eq!(view["content"], "reply");
    assert_eq!(desktop_message(&turn, "task", &V::Null, false)["content"], turn["content"]);
}

#[test]
fn chat_opening_is_visible_while_the_first_call_is_still_being_prepared() {
    let mut turn = json!({"id":"run","role":"assistant","content":"我来核对。","timeline":[{"type":"text","text":"我来核对。"}]});
    let render = |t: &V| desktop_message(t, "chat", &json!("run"), true);
    assert_eq!(render(&turn)["content"], "");
    assert_eq!(render(&turn)["waiting"], "now");
    turn["openingReady"] = json!(true);
    assert!(render(&turn)["waiting"].is_null());
    assert_eq!(render(&turn)["content"], "我来核对。");
    turn["timeline"] = json!([{"type":"text","text":"我来核对。"},{"type":"tool","tool":{"name":"web_read","state":"done"}},{"type":"text","text":"未完成"}]);
    assert_eq!(render(&turn)["content"], "我来核对。");
    assert_eq!(render(&turn)["waiting"], "now");
}

#[test]
fn retries_stay_in_the_task_and_the_final_limitation_is_preserved() {
    let turn = json!({"role":"assistant","id":"r","content":"Checking.Retrying.Unverified.",
        "timeline":[{"type":"text","text":"Checking."},
        {"type":"tool","tool":{"id":"1","name":"web_search","state":"error"}},
        {"type":"text","text":"Retrying."},
        {"type":"tool","tool":{"id":"2","name":"web_read","state":"done"}},
        {"type":"text","text":"Unverified."}]});
    for active in [json!("r"), V::Null] {
        let chat = desktop_message(&turn, "chat", &active, true);
        assert!(!chat.to_string().contains("Retrying."));
        assert_eq!(chat["content"], if active.is_null() {"Checking.Unverified."} else {"Checking."});
        assert!(desktop_message(&turn, "task", &active, false).to_string().contains("Retrying."));
    }
}
