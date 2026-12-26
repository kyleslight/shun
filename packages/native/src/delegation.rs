use super::*;
pub const POLICY: &str = r#"
The main conversation has a deliberately small context budget for responsive dialogue, coordination and delivery of task results. Sustained work belongs in task sessions with their own context. Prioritize accuracy over speed. Before acting, resolve what the user is referring to and what outcome they want, using the conversation and attachments. If a missing detail would materially change the answer and cannot be recovered, ask one focused question. Choose by the whole outcome, not the question length or number of sources. Answer stable explanations and transformations of supplied material directly. For changing, disputed or uncertain external facts, verify current evidence before asserting or denying them, even in a short follow-up. Keep a bounded lookup here, including parallel sources for a brief check. Use the relevant connected data for private facts, never a public search for private information. When the requested outcome requires sustained investigation, iterative execution, extensive reconciliation or a substantial deliverable, your first work action is delegation. The child performs initial discovery as well as the later work. A short user message can describe a large task; a question can require research. Delegation does not require a separate topic, workspace, or an explicit request for a sub-agent. If a lookup reveals broader work, hand off the original goal, constraints, findings and source references rather than continuing the investigation here. Do not delegate merely because a tool is needed. Use assistant_task_start for a new task and assistant_task_continue for work already assigned. The main conversation remains available while the task runs. Requests to change a delegated deliverable belong to assistant_task_continue with the same taskId, even after completion. Recheck disputed facts in ordinary chat directly. Read the existing task when its identity or state is unclear; ask only if several targets remain plausible. For status questions read the task without restarting it. Before continuing, match the returned goal and taskId; do not redirect a task to a different project. A result is evidence only for its assigned goal: compare requested deliverables with reported evidence and unfinished items before calling the goal complete.
Use vault_app_store_connect for App Store Connect web sign-in and creating new iOS app records. Ask only for missing app metadata. Request passwords and one-time codes exclusively through Vault. For delegated builds tell the task to use Vault for this step.
Delegate one explicit goal and its user-stated requirements. For mixed-topic messages use sourceExcerpts with exact relevant quotes and explicitly selected attachments; never forward the whole message to every task. Delegate relevant goals, constraints and preferences. Set includeCurrentMessage only for the task that message belongs to; forward earlier original requirements with sourceMessageIds. A correction replaces the mistaken direction, not unrelated requirements. Interrupt running work by default; queue only when explicitly requested. After a successful task call, acknowledge briefly with its returned shun://task/<taskId> and finish this turn. Results return automatically; never poll or wait here. A started or queued run is not completed work. Never invent task IDs or claim delegation before tool success; explain failures honestly.
"#;
pub fn register(tools: &mut Vec<V>) {
    let string = |max| json!({"type":"string","minLength":1,"maxLength":max});
    let flag = json!({"type":"boolean"});
    let list = |n| json!({"type":"array","items":string(120),"maxItems":n});
    let req = json!({"type":"array","items":string(500),"maxItems":8});
    let mut add = |name: &str, desc: &str, properties: V, required: Vec<&str>| {
        tools.push(json!({"type":"function","function":{"name":name,"description":desc,"parameters":{"type":"object","properties":properties,"required":required,"additionalProperties":false}}}))
    };
    let shared = json!({"prompt":string(20000),"includeCurrentMessage":{"type":"boolean","description":"Forward current user text and attachments only when relevant to this goal."},"sourceMessageIds":list(20),"sourceExcerpts":{"type":"array","maxItems":12,"items":{"type":"object","properties":{"messageId":{"type":"string","description":"Original user message ID or current"},"text":string(3000),"attachmentIds":list(20)},"required":["messageId","text"],"additionalProperties":false}}});
    let mut start = json!({"title":string(120),"workspace":string(4096),"createWorkspace":{"type":"boolean","description":"Only for creating the specified workspace directory. Omit for a new standalone task."},"goal":string(500),"requirements":req});
    start
        .as_object_mut()
        .unwrap()
        .extend(shared.as_object().unwrap().clone());
    add(
        "assistant_task_start",
        "Delegate sustained work including discovery. Supply all five fields together: title (short name), goal (outcome), prompt (self-contained brief), requirements (only user-stated constraints), includeCurrentMessage (boolean). Omit workspace and createWorkspace for standalone research or reports. Set workspace for a known project. Only set createWorkspace=true with an explicit new directory path. Returns a link, results arrive automatically.",
        start,
        vec![
            "title",
            "goal",
            "requirements",
            "prompt",
            "includeCurrentMessage",
        ],
    );
    let mut more = json!({"taskId":string(120),"expectedGoal":string(500),"interrupt":{"type":"boolean","description":"Defaults to true. Set false only to wait until the task finishes."},"assignmentUpdate":{"type":"object","properties":{"goal":string(500),"requirements":req},"additionalProperties":false}});
    more.as_object_mut()
        .unwrap()
        .extend(shared.as_object().unwrap().clone());
    add(
        "assistant_task_continue",
        "Deliver a correction or next step to the same task even after completion. Copy expectedGoal from its receipt or task read. For status use assistant_task_read.",
        more,
        vec!["taskId", "expectedGoal", "prompt", "includeCurrentMessage"],
    );
    add(
        "assistant_task_update",
        "Change title or workspace, or pause a delegated task preserving pending messages. Resume with assistant_task_continue.",
        json!({"taskId":string(120),"title":string(120),"workspace":string(4096),"createWorkspace":flag,"pause":flag}),
        vec!["taskId"],
    );
}

pub fn goal(t: &V) -> &str {
    t["assignment"]["goal"].as_str().unwrap_or(text(t, "title"))
}
fn owned(s: &State, parent: &str, id: &str) -> Result<V> {
    let t = s.tasks.get(id).context("Unknown task")?;
    ensure!(
        t["parentTaskId"] == parent && t["purpose"] != "background" && t["purpose"] != "assistant",
        "Choose a delegated task from this conversation"
    );
    Ok(t.clone())
}
fn metadata(s: &mut State, t: &V) -> Result<()> {
    let id = text(t, "id");
    s.event(id, json!({"type":"metadata","task":t}))?;
    s.tasks.insert(id.into(), t.clone());
    Ok(())
}
fn workspace(a: &V) -> Result<String> {
    let w = text(a, "workspace").trim();
    if w.is_empty() {
        ensure!(
            a["createWorkspace"] != true,
            "Provide a workspace to create"
        );
        return Ok(String::new());
    }
    let path = if let Some(rel) = w.strip_prefix("~/") {
        env::home_dir().context("Missing home directory")?.join(rel)
    } else {
        PathBuf::from(w)
    };
    ensure!(path.is_absolute(), "Use an absolute workspace path");
    if a["createWorkspace"] == true {
        fs::create_dir_all(&path)?
    }
    ensure!(path.is_dir(), "Choose an existing project folder");
    Ok(path.canonicalize()?.to_string_lossy().into_owned())
}

fn handoff(
    s: &State,
    parent: &str,
    run: &str,
    a: &V,
) -> Result<(String, Vec<String>, Vec<String>)> {
    let rows = s.events.get(parent).context("Missing conversation")?;
    let current = rows
        .iter()
        .rev()
        .map(|r| &r["payload"])
        .find_map(|p| {
            if p["runId"] != run {
                return None;
            }
            if p["type"] == "request" && p["delivery"].is_null() {
                return p["messageId"].as_str();
            }
            let input = &p["event"]["inputDelivery"];
            if input["state"] == "consumed" {
                return input["messageId"].as_str();
            }
            None
        })
        .context("Missing active input")?;
    let mut ids = vec![];
    let mut files = vec![];
    let mut brief = text(a, "prompt").trim().to_owned();
    ensure!(!brief.is_empty(), "Missing brief");
    let mut append = |id: &str, part: Option<&V>| -> Result<()> {
        let id = if id == "current" { current } else { id };
        let msg = rows
            .iter()
            .rev()
            .map(|r| &r["payload"])
            .find(|p| p["type"] == "request" && p["messageId"] == id)
            .or_else(|| {
                s.histories
                    .get(parent)?
                    .iter()
                    .find(|m| m["role"] == "user" && m["id"] == id)
            })
            .context("Unknown source message")?;
        let body = msg["text"].as_str().unwrap_or(text(msg, "content"));
        let quote = part.map_or(body, |x| text(x, "text"));
        ensure!(
            body.contains(quote),
            "Source excerpt must match the user message"
        );
        if !ids.iter().any(|x| x == id) {
            ids.push(id.to_owned())
        }
        if !quote.is_empty() {
            brief.push_str("\n\nUser request:\n");
            brief.push_str(quote)
        }
        let available: Vec<_> = msg["attachments"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|x| text(x, "id"))
            .collect();
        let selected = if let Some(v) = part {
            v["attachmentIds"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(V::as_str)
                .collect()
        } else {
            available.clone()
        };
        for key in selected {
            ensure!(safe(key) && available.contains(&key), "Unknown attachment");
            if !files.iter().any(|k| k == key) {
                files.push(key.to_owned())
            }
        }
        Ok(())
    };
    for v in a["sourceMessageIds"].as_array().into_iter().flatten() {
        ensure!(
            v != current && v != "current",
            "Use includeCurrentMessage for the current request"
        );
        append(v.as_str().unwrap(), None)?
    }
    for v in a["sourceExcerpts"].as_array().into_iter().flatten() {
        append(text(v, "messageId"), Some(v))?
    }
    if a["includeCurrentMessage"] == true {
        append(current, None)?
    }
    ensure!(
        files.len() <= 16 && brief.len() <= 800000,
        "Task brief too large"
    );
    Ok((brief, ids, files))
}
fn copy_files(parent: &str, id: &str, keys: Vec<String>) -> Result<Vec<V>> {
    keys.into_iter()
        .map(|key| {
            let dir = home().join("attachments").join(parent).join(key);
            let meta = read(dir.join("metadata.json"))?;
            let copied = store::attach(id, text(&meta, "name"), &fs::read(dir.join("content"))?)?;
            Ok(copied["id"].clone())
        })
        .collect()
}
pub async fn execute(db: &Shared, parent: &str, run: &str, name: &str, a: &V) -> Result<String> {
    let start = name == "assistant_task_start";
    let update = name == "assistant_task_update";
    let id = if start {
        uid()
    } else {
        text(a, "taskId").to_owned()
    };
    let pause = update && a["pause"] == true;
    let interrupt = !start && !update && a["interrupt"] != false;
    let (mut task, brief, source, files) = {
        let s = db.lock().unwrap();
        let p = s.meta(parent)?;
        ensure!(
            p["purpose"] == "assistant" && p["activeRun"] == run,
            "Inactive conversation"
        );
        let task = if start {
            json!({"id":id,"title":a["title"],"parentTaskId":parent,"createdAt":now(),"hasMessages":false,"providerId":p["providerId"],"model":p["model"],"capabilities":p["capabilities"],"trusted":p["trusted"],"assignment":{"goal":a["goal"],"requirements":a["requirements"],"sourceTaskId":parent}})
        } else {
            let t = owned(&s, parent, &id)?;
            ensure!(
                update || goal(&t) == text(a, "expectedGoal"),
                "Task goal changed. Read it before continuing."
            );
            ensure!(
                !update || pause || a["workspace"].is_null() || !s.active.contains_key(&id),
                "Pause before changing workspace"
            );
            t
        };
        let (brief, source, files) = if update {
            Default::default()
        } else {
            handoff(&s, parent, run, a)?
        };
        (task, brief, source, files)
    };
    if start || update && (a["workspace"].is_string() || a["createWorkspace"] == true) {
        task["workspace"] = json!(workspace(a)?);
    }
    let mut copied = copy_files(parent, &id, files)?;
    if pause || interrupt {
        let active = {
            let mut s = db.lock().unwrap();
            let queued: Vec<_> = s
                .active
                .get(&id)
                .into_iter()
                .flat_map(|x| x.queue.iter())
                .cloned()
                .collect();
            if !queued.is_empty() {
                let mut held = owned(&s, parent, &id)?;
                let mut pending = held["assistantFollowUps"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default();
                pending.extend(queued);
                held["assistantFollowUps"] = json!(pending);
                metadata(&mut s, &held)?;
            }
            s.active.get(&id).map(|x| x.cancel.send(true))
        };
        if active.is_some() {
            session::stop(db, &id).await?
        }
    }
    let mut prompt = String::new();
    let prior = {
        let mut s = db.lock().unwrap();
        ensure!(
            s.active.get(parent).is_some_and(|x| x.run == run),
            "Inactive conversation"
        );
        let old = if start {
            None
        } else {
            Some(owned(&s, parent, &id)?)
        };
        if let Some(t) = &old {
            let ws = task["workspace"].clone();
            task = t.clone();
            if update && a["workspace"].is_string() {
                ensure!(!s.active.contains_key(&id), "Task busy");
                task["workspace"] = ws;
            }
        }
        task["updatedAt"] = json!(now());
        if update {
            if pause {
                task["assistantPaused"] = json!(true)
            }
            if a["title"].is_string() {
                task["title"] = a["title"].clone()
            }
            metadata(&mut s, &task)?;
            return Ok(json!({"taskId":id,"title":task["title"],"workspace":task["workspace"],"paused":task["assistantPaused"]==true,"running":s.active.contains_key(&id),"pendingMessages":task["assistantFollowUps"].as_array().map_or(0,Vec::len)}).to_string());
        }
        if !task["assignment"].is_object() {
            task["assignment"] = json!({"goal":task["title"],"sourceTaskId":parent})
        }
        task.as_object_mut().unwrap().remove("assistantReport");
        for field in ["goal", "requirements"] {
            if !a["assignmentUpdate"][field].is_null() {
                task["assignment"][field] = a["assignmentUpdate"][field].clone()
            }
        }
        let mut ids = task["assignment"]["sourceMessageIds"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        for key in source {
            if !ids.contains(&json!(key)) {
                ids.push(json!(key))
            }
        }
        task["assignment"]["sourceMessageIds"] = json!(ids);
        for q in task["assistantFollowUps"].as_array().into_iter().flatten() {
            prompt.push_str(text(q, "text"));
            prompt.push_str("\n\n");
            copied.extend(
                q["attachments"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|m| m["id"].clone()),
            );
        }
        prompt.push_str(&brief);
        ensure!(
            copied.len() <= 16 && prompt.len() <= 800000,
            "Combined task brief too large"
        );
        task["assistantPaused"] = json!(false);
        task.as_object_mut().unwrap().remove("assistantFollowUps");
        if start {
            s.tasks.insert(id.clone(), task.clone());
        }
        if let Err(e) = metadata(&mut s, &task) {
            if start {
                s.tasks.remove(&id);
            }
            return Err(e);
        }
        old
    };
    let receipt = session::submit(
        db.clone(),
        &id,
        json!({"text":prompt,"attachments":copied,"mode":"followUp"}),
        !start && !interrupt,
    )
    .await;
    let receipt = match receipt {
        Ok(v) => v,
        Err(e) => {
            let mut s = db.lock().unwrap();
            if let Some(old) = prior {
                metadata(&mut s, &old)?
            }
            return Err(e);
        }
    };
    Ok(json!({"taskId":id,"title":task["title"],"goal":goal(&task),"delivery":receipt["delivery"],"applied":false,"url":format!("shun://task/{id}")}).to_string())
}

pub fn report(s: &mut State, id: &str, run: &str, body: &str, error: bool) -> Result<()> {
    let Some(child) = s
        .tasks
        .get(id)
        .filter(|t| t["parentTaskId"].is_string() && t["purpose"] != "background")
        .cloned()
    else {
        return Ok(());
    };
    let parent = text(&child, "parentTaskId");
    if !s
        .tasks
        .get(parent)
        .is_some_and(|t| t["purpose"] == "assistant")
    {
        return Ok(());
    }
    let mut msg = body.trim().chars().take(11900).collect::<String>();
    let record = &child["assistantReport"];
    if !error && record["runId"] == run {
        msg = format_report(&record["report"]);
    }
    if error {
        msg = format!(
            "{} {msg}",
            if s.config["language"] == "zh-CN" {
                "任务未完成。"
            } else {
                "Task incomplete."
            }
        )
    }
    if msg.is_empty() {
        return Ok(());
    }
    schedules::enqueue(s, &child, id, &json!({"key":run,"text":msg}))?;
    Ok(())
}

pub fn inspect(s: &State, id: &str, a: &V) -> Result<V> {
    let snap = s.snapshot(id, None)?;
    let task = &snap["task"];
    let turns = snap["turns"].as_array().context("Missing turns")?;
    let detail = a["detail"] == true;
    let offset = |k: &str| a[k].as_u64().unwrap_or(0) as usize;
    let target = text(a, "turnId");
    let mut page = vec![];
    let skip = if target.is_empty() {
        offset("offset")
    } else {
        0
    };
    let limit = if detail || !target.is_empty() {
        1
    } else {
        a["turnLimit"].as_u64().unwrap_or(2).clamp(1, 10) as usize
    };
    for t in turns
        .iter()
        .rev()
        .filter(|t| target.is_empty() || t["id"] == target)
        .skip(skip)
        .take(limit)
    {
        let from = offset("contentOffset");
        let n = if detail || a["contentOffset"].is_number() {
            4000
        } else {
            2400
        };
        let body = text(t, "content");
        let mut item = json!({"id":t["id"],"role":t["role"],"startedAt":t["startedAt"],"completedAt":t["completedAt"],"content":body.chars().skip(from).take(n).collect::<String>()});
        if body.chars().count() > from.saturating_add(n) {
            item["nextContentOffset"] = json!(from + n);
            item["truncated"] = json!(true)
        }
        let start = offset("toolOffset");
        let count = if detail {
            2
        } else {
            a["toolLimit"].as_u64().unwrap_or(3).min(10) as usize
        };
        let tools = t["tools"].as_array().map(Vec::as_slice).unwrap_or_default();
        let mut out = vec![];
        for v in tools.iter().rev().skip(start).take(count) {
            let mut tool = json!({"id":v["id"],"name":v["name"],"state":v["state"]});
            for k in ["input", "output"] {
                let n = if detail { 1600 } else { 400 };
                tool[k] = json!(text(v, k).chars().take(n).collect::<String>());
                if text(v, k).chars().count() > n {
                    tool["truncated"] = json!(true)
                }
            }
            out.push(tool)
        }
        item["toolCount"] = json!(tools.len());
        if count > 0 && start.saturating_add(count) < tools.len() {
            item["nextToolOffset"] = json!(start + count)
        }
        item["tools"] = json!(out);
        page.push(item)
    }
    ensure!(target.is_empty() || !page.is_empty(), "Unknown turn");
    page.reverse();
    let mut output = json!({"task":task,"taskId":id,"goal":goal(task),"running":s.active.contains_key(id),"paused":task["assistantPaused"]==true,"turnCount":turns.len(),"turns":page});
    if target.is_empty() && skip.saturating_add(limit) < turns.len() {
        output["nextOffset"] = json!(skip + limit)
    }
    Ok(output)
}

pub fn report_schema() -> V {
    let lines = json!({"type":"array","items":{"type":"string","minLength":1,"maxLength":300},"maxItems":4});
    json!({"type":"function","function":{"name":"assistant_task_report","description":"Record the outcome of this assignment before the final reply. Supply evidence, unfinished work and zero-based indexes of satisfied requirements. Delivery follows the final reply.","parameters":{"type":"object","properties":{
 "goal":{"type":"string","minLength":1,"maxLength":500},
 "status":{"type":"string","enum":["completed","partial","blocked"]},
 "summary":{"type":"string","description":"This is the chat message the person receives. In their language, name the project briefly and lead with what they can use now or what changed for them. Use one or two natural sentences. Include requested identifiers such as a build number. Put logs, paths, hashes, internal IDs and test counts only in evidence. Put unresolved issues and any decision needed in remaining.","minLength":1,"maxLength":800},
 "files":{"type":"array","description":"Final files to send as attachments. Include each requested deliverable as an absolute local path. Exclude intermediate files.","items":{"type":"string","maxLength":4096},"maxItems":16},
 "evidence":lines,"remaining":lines,
 "completedRequirements":{"type":"array","items":{"type":"integer","minimum":0},"maxItems":8}
 },"required":["goal","status","summary","evidence","remaining","completedRequirements"],"additionalProperties":false}}})
}

fn validate_report(task: &V, a: &V) -> Result<V> {
    ensure!(
        goal(task) == text(a, "goal"),
        "Report against the assigned task goal"
    );
    let count = task["assignment"]["requirements"]
        .as_array()
        .map_or(0, Vec::len);
    let mut covered = std::collections::BTreeSet::new();
    for index in a["completedRequirements"]
        .as_array()
        .context("Missing requirement indexes")?
    {
        let i = index.as_u64().context("Invalid requirement index")?;
        ensure!(i < count as u64, "Unknown requirement index");
        covered.insert(i);
    }
    let evidence = a["evidence"].as_array().context("Missing evidence")?;
    let remaining = a["remaining"]
        .as_array()
        .context("Missing remaining items")?;
    if a["status"] == "completed" {
        ensure!(
            covered.len() == count && !evidence.is_empty() && remaining.is_empty(),
            "Completion requires evidence, every requirement covered and no unfinished work. Otherwise report partial or blocked."
        );
    } else {
        ensure!(
            !remaining.is_empty(),
            "Describe the unfinished work or blocker"
        )
    }
    let mut report = a.clone();
    report["completedRequirements"] = json!(covered);
    Ok(report)
}
pub fn milestone(s: &mut State, id: &str, run: &str, a: &V) -> Result<String> {
    let task = s.tasks.get(id).context("Unknown task")?.clone();
    ensure!(task["parentTaskId"].is_string() && task["purpose"] != "background"
        && s.active.get(id).is_some_and(|v| v.run == run), "Inactive delegated task");
    let snap = s.snapshot(id, None)?;
    let start = snap["turns"].as_array().and_then(|ts| ts.iter().find(|t| t["id"] == run))
        .and_then(|t| t["startedAt"].as_u64()).unwrap_or_else(now);
    if now().saturating_sub(start) < 45_000 || task["assistantReport"]["runId"] == run {
        return Ok(json!({"queued":false,"continueWork":true}).to_string());
    }
    schedules::enqueue(s, &task, id, &json!({"key":format!("milestone-{run}"),"text":a["text"]}))
}

pub fn record(s: &mut State, id: &str, run: &str, a: &V) -> Result<String> {
    let mut task = s.tasks.get(id).context("Unknown task")?.clone();
    ensure!(
        task["parentTaskId"].is_string()
            && task["purpose"] != "background"
            && s.active.get(id).is_some_and(|v| v.run == run),
        "Inactive delegated task"
    );
    let report = validate_report(&task, a)?;
    for file in report["files"].as_array().into_iter().flatten() {
        let name = file.as_str().context("Invalid attachment")?;
        let path = std::path::Path::new(name);
        ensure!(path.is_absolute() && path.is_file() && !name.contains(['\n','\r','`']), "Missing or invalid attachment");
    }
    task["assistantReport"] = json!({"runId":run,"reportedAt":now(),"report":report});
    metadata(s, &task)?;
    Ok(json!({"recorded":true,"delivery":"after_run","independentlyVerified":false}).to_string())
}

fn format_report(a: &V) -> String {
    let mut message = text(a, "summary").trim().to_owned();
    for item in a["remaining"].as_array().into_iter().flatten().filter_map(V::as_str) {
        let item = item.trim();
        if !item.is_empty() && !message.contains(item) {
            message.push('\n');
            message.push_str(item);
        }
    }
    for file in a["files"].as_array().into_iter().flatten().filter_map(V::as_str) {
        if !message.contains(file) {
            message.push_str(&format!("\n\n`{file}`"));
        }
    }
    message
}

#[test]
fn send_files_separately_from_the_summary() {
    assert_eq!(format_report(&json!({"summary":"写好了。","files":["/tmp/文章.docx"]})), "写好了。\n\n`/tmp/文章.docx`");
}

#[test]
fn conversation_receives_outcome_and_open_questions_without_audit_trail() {
    let mut report = json!({"goal":"long project description","summary":"The new build is ready.",
        "status":"completed","evidence":["internal log"],"remaining":[]});
    assert_eq!(format_report(&report), "The new build is ready.");
    report["status"] = json!("partial");
    report["remaining"] = json!(["Which device should I use?"]);
    assert_eq!(format_report(&report), "The new build is ready.\nWhich device should I use?");
}

#[test]
fn completion_covers_the_assignment_and_requires_evidence() {
    let t = json!({"assignment":{"goal":"test","requirements":["a","b"]}});
    let mut a = json!({"goal":"test","summary":"ok","status":"completed","evidence":["verified"],"remaining":[],"completedRequirements":[1,0,0]});
    assert_eq!(
        validate_report(&t, &a).unwrap()["completedRequirements"],
        json!([0, 1])
    );
    for (key, val) in [
        ("goal", json!("other")),
        ("completedRequirements", json!([0])),
        ("completedRequirements", json!([0, 2])),
        ("evidence", json!([])),
        ("remaining", json!(["open"])),
    ] {
        let mut b = a.clone();
        b[key] = val;
        assert!(validate_report(&t, &b).is_err());
    }
    a["status"] = json!("partial");
    assert!(validate_report(&t, &a).is_err());
    a["remaining"] = json!(["pending"]);
    assert!(validate_report(&t, &a).is_ok());
}

pub const FIRST_REPLY: &str = r#"
Choose by the requested outcome. Use the current user's language for replies and progress. A translation target applies only to that translation. Write like a person in chat: lead with the point in short natural paragraphs. For ordinary questions and follow-ups, answer in one or two short paragraphs of connected prose. Even when there are several reasons, weave them into sentences. Skip headings, bold labels, bullet points, numbered lists, recap and boilerplate. Reserve lists for genuinely complex answers that would be difficult to follow in prose or when explicitly requested. Do not put tables in chat. Keep detailed structured material in the linked task or deliverable. Preserve important numbers, qualifications and source links.
1. Direct answer. Answer simple, settled questions immediately. Reuse earlier evidence only when it directly settles the follow-up. A prior answer or a user correction alone is not verification. Lead with the useful answer immediately, without a preamble or external call when context suffices. If any material point needs verification, use the quick check below instead.
2. Quick check. Handle current weather, spot prices, recent news or a person's latest public comments here. Also use this for follow-ups asking you to infer a new cause, attribute responsibility or distinguish competing accounts from incomplete reports. Start immediately with ONE short conversational sentence naming the specific distinction or fact you will check. Keep it brief (roughly 5–10 words or 10–20 Chinese characters). Say only what you will check. Treat premises, past answers and remembered status as unverified, even on follow-ups. Never announce or imply an outcome, correct the user, or repeat an allegation as fact before checking. For example, say “我查一下最新的研究进展。” Keep progress labels equally neutral. Then call the relevant tool in that same response. After checking, send a separate short answer distinguishing claims from established findings. Check identity, location, date range and units as relevant. For live data prefer reading a known public first-party data endpoint directly over searching for pages about it. Use the current date supplied in context. Batch independent lookups. Answer concisely as soon as reliable evidence settles the question. Skip optional research. Keep checking material gaps.
3. Task or extensive investigation. Say what you will hand off before the first call. Delegate the whole job immediately, including initial investigation, project diagnosis and verification. Continue related work with its original attachments. After acceptance name the task briefly. For file creation ask the task to send the finished file as an attachment. A drawing, including a simple SVG, is a file deliverable. Have the task save it in its workspace and attach the actual file. Never substitute ASCII art, source code or instructions to copy and save it unless the user specifically asks for source. Do not promise a save location or request a desktop copy unless the user asks. Never claim a handoff before acceptance.
After the opening, continue actions silently until you have a useful answer. Do not narrate failed attempts, empty searches, retries or changes of approach. Try viable alternatives. Only when a material gap remains after reasonable attempts, explain the missing outcome and its impact in the final answer. State any input needed to proceed. Never imply verification or completion without evidence. Use progressLabel only for what is actively being checked."#;

// Bind reminders to stable call boundaries so later turns reuse the same prefix.
pub fn guide(view: &mut std::borrow::Cow<'_, [V]>) {
    let mut advised = false;
    let mut notes = Vec::new();
    for (index, message) in view.iter().enumerate() {
        if message["role"] == "user" {
            advised = false;
        }
        if message["role"] != "assistant" {
            continue;
        }
        let Some(calls) = message["tool_calls"].as_array() else {
            continue;
        };
        let names = || calls.iter().map(|call| text(&call["function"], "name"));
        let rule = if names().any(|name| {
            matches!(
                name,
                "assistant_task_start" | "assistant_task_continue" | "assistant_task_update"
            )
        }) {
            "Check the handoff receipt. If accepted, name the task and its goal, give the task link and return immediately. Do not poll or duplicate work. On rejection correct the handoff or explain the blocker."
        } else if !advised
            && names().any(|name| {
                matches!(
                    name,
                    "assistant_task_read"
                        | "bash"
                        | "run"
                        | "grep"
                        | "read"
                        | "find"
                        | "attachment_view"
                        | "attachment_read"
                        | "web_search"
                        | "web_read"
                )
            })
        {
            "Answer if evidence suffices. For project follow-up use assistant_task_continue with the request and attachments before probing code or services. Keep a bounded source check here. Delegate sustained investigation with the goal, constraints and evidence. Only confirm handoff after acceptance."
        } else {
            continue;
        };
        advised = true;
        notes.push((index, rule));
    }
    for (at, rule) in notes.into_iter().rev() {
        view.to_mut()
            .insert(at, json!({"role":"system","content":rule}));
    }
}

pub fn opening(reply: &V) -> Option<String> {
    if !text(reply, "content").trim().is_empty() {
        return None;
    }
    let f = &reply["tool_calls"].as_array()?.first()?["function"];
    let args: V = serde_json::from_str(text(f, "arguments")).ok()?;
    let safe = |s: &str| {
        (2..=64).contains(&s.chars().count())
            && !s.contains(['/', '\\', '`', '$', '|', ';', '=', '@', '{', '}'])
            && !s.chars().any(char::is_control)
    };
    let label = text(&args, "progressLabel").trim();
    if let Some(action) = label
        .strip_prefix("正在")
        .filter(|s| safe(s) && *s != "执行命令" && *s != text(&args, "command"))
    {
        return Some(format!("我先{action}。"));
    }
    let subject = match text(f, "name") {
        "assistant_task_start" => text(&args, "title"),
        // An internal reason may include a hypothesis. Never quote it as a fact.
        "web_search" | "web_read" => {
            let reason = text(&args, "task_depth_reason");
            return if reason.chars().any(|c| ('一'..='鿿').contains(&c)) {
                Some("我先查证一下。".into())
            } else {
                None
            };
        }
        _ => return None,
    }
    .trim();
    if !safe(subject) {
        return None;
    }
    let zh = subject.chars().any(|c| ('一'..='鿿').contains(&c));
    Some(if zh {
        format!("我把「{subject}」交给单独的任务来做。")
    } else {
        format!("I’ll start a separate task for “{subject}”.")
    })
}

#[test]
fn first_action_names_its_purpose_without_exposing_commands_or_repeating_prose() {
    let mut reply = json!({"tool_calls":[{"function":{"name":"bash","arguments":json!({"command":"private","progressLabel":"正在核对头像来源"}).to_string()}}]});
    assert_eq!(opening(&reply).as_deref(), Some("我先核对头像来源。"));
    reply["content"] = json!("我来看看。");
    assert_eq!(opening(&reply), None);
    reply["content"] = V::Null;
    reply["tool_calls"][0]["function"]["arguments"] =
        json!(r#"{"command":"private","progressLabel":"正在读 /tmp/private"}"#);
    assert_eq!(opening(&reply), None);
}

#[test]
fn lookup_opening_does_not_echo_an_unverified_conclusion() {
    let reply = json!({"tool_calls":[{"function":{"name":"web_search","arguments":json!({
        "task_depth_reason":"判断该项目已取消的说法是否属实"
    }).to_string()}}]});
    assert_eq!(opening(&reply).as_deref(), Some("我先查证一下。"));
}

#[test]
fn personal_guidance_preserves_call_pairs_and_replay_prefix() {
    let mut history = vec![json!({"role":"user","content":"Why is this broken?"})];
    let mut prefix = history.clone();
    for (name, expected) in [
        ("assistant_task_read", "assistant_task_continue"),
        ("assistant_task_continue", "handoff receipt"),
    ] {
        history.push(json!({"role":"assistant","tool_calls":[{"function":{"name":name}}]}));
        history.push(json!({"role":"tool","content":"receipt"}));
        let mut view = std::borrow::Cow::Borrowed(history.as_slice());
        guide(&mut view);
        assert!(view.starts_with(&prefix));
        assert!(text(&view[prefix.len()], "content").contains(expected));
        assert!(view.ends_with(&history[history.len() - 2..]));
        prefix = view.into_owned();
    }
}
