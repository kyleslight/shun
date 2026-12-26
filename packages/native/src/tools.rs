use super::*;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::Command;

async fn capture(
    mut reader: impl AsyncRead + Unpin,
    log: Option<Arc<Mutex<fs::File>>>,
) -> Result<Vec<u8>> {
    let mut out = vec![];
    let mut buf = [0u8; 8192];
    loop {
        let n = reader.read(&mut buf).await?;
        if n == 0 {
            break;
        }
        let keep = n.min(512_000 - out.len());
        if keep == 0 {
            continue;
        }
        out.extend_from_slice(&buf[..keep]);
        if let Some(file) = &log {
            std::io::Write::write_all(&mut *file.lock().unwrap(), &buf[..keep])?;
        }
    }
    Ok(out)
}
pub fn working(t: &V) -> PathBuf {
    let ws = text(t, "workspace");
    if ws.is_empty() {
        root().join("standalone").join(text(t, "id"))
    } else {
        ws.into()
    }
}
fn first_standalone(task: &V, config: &V, cwd: &Path) -> Result<bool> {
    Ok(text(task, "workspace").is_empty()
        && task["purpose"].is_null()
        && task["hasMessages"] != true
        && config["executionStrategy"] != "deliberate"
        && fs::read_dir(cwd)?.next().is_none())
}

#[test]
fn standalone_guidance_is_limited_to_a_fresh_empty_directory() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let empty = json!({});
    assert!(first_standalone(&empty, &empty, dir.path())?);
    for task in [json!({"purpose":"assistant"}), json!({"workspace":dir.path()}), json!({"hasMessages":true})] {
        assert!(!first_standalone(&task, &empty, dir.path())?);
    }
    assert!(!first_standalone(&empty, &json!({"executionStrategy":"deliberate"}), dir.path())?);
    fs::write(dir.path().join("notes"), "existing")?;
    assert!(!first_standalone(&empty, &empty, dir.path())?);
    Ok(())
}
fn instruction_scope(task: &V) -> &'static str {
    match text(task, "purpose") {
        "assistant" => "This is the personal assistant session.",
        "background" => "This is a background task. Instructions for the personal assistant session do not apply here.",
        _ => "This is a regular task, separate from the personal assistant. Do not follow references to the personal assistant’s private instructions in this task.",
    }
}

#[test]
fn instruction_scope_uses_task_identity_even_without_a_project() {
    let regular = instruction_scope(&json!({"workspace":""}));
    assert!(regular.contains("regular task"));
    assert_eq!(regular, instruction_scope(&json!({"workspace":"/work","hasMessages":true})));
    assert_ne!(regular, instruction_scope(&json!({"purpose":"assistant"})));
    assert!(instruction_scope(&json!({"purpose":"background"})).contains("background task"));
}

pub fn context(s: &State, t: &V) -> Result<Vec<V>> {
    let cwd = working(t);
    if text(t, "workspace").is_empty() {
        fs::create_dir_all(&cwd)?
    }
    ensure!(cwd.is_dir(), "Project directory unavailable");
    let mut prompt = if t["purpose"] == "assistant" {
        format!("{}\nIn your replies, link source names directly using [descriptive title](https://...) with the actual verified destination. When a tool accepts progressLabel, supply it on each call in the user's language. Describe the concrete action and its object in one short present-tense phrase, e.g. 正在核对周末的余票 or Comparing the two invoices. Update it when the purpose changes. No tool names, command text, private data, or claims about a result. This caption does not replace the opening sentence. For delegated work, return after the handoff receipt. The child verifies the outcome.", recall::INSTRUCTIONS)
    } else {
        "You are Shun, a coding assistant. Answer conversational messages directly and briefly. Use tools only when needed for the requested outcome. Report errors accurately. Read attached files by their attachment IDs.".to_owned()
    };
    if t["purpose"] == "assistant" {
        prompt.push_str("\nRespond in the user's language and scope. Answer familiar names, established translations, definitions and simple explanations directly without looking them up, unless the user requests a check or there is genuine ambiguity. When verification is needed, first send one short neutral sentence about what to check, then start the lookup in the same response. Use fact_lookup for bounded checks. Prefer primary sources and distinguish a source's claims from established facts. Check dates, arithmetic and units.\n");
        prompt.push_str(web::RULES);
    } else {
        if preview::enabled() {
            prompt.push_str("\nBrowser Preview is ready. For development servers use background_start with preview_url. For standalone HTML, browser_debug serves the path on a local port. Both browser_debug and browser_preview_act accept steps. Batch known sequences when later actions do not depend on interpreting earlier results. Continue on the same page with browser_preview_act to keep state. Time advances between calls. Inspect intermediate and final states, screenshots, console and network evidence as appropriate. A changed canvas fingerprint shows pixels changed, not that behavior is correct. For simulator screenshot comparisons, preserve aspect ratios with object-fit:contain and align-items:start. No shell browser setup or dependency probing is needed.");
        }
        prompt.push_str("\nRespond in the user's language and scope. Answer simple questions briefly. Batch independent reads, inspect only what the next change requires, and avoid repeated setup. In empty projects build a small working version first, test and refine. Read relevant Skills' SKILL.md on demand and follow their entry points.\\n");
        prompt.push_str(match text(&s.config, "executionStrategy") {
            "fast" => "Group independent work and avoid duplicate setup.",
            "deliberate" => "Inspect relevant contracts and call paths before editing, then implement once the evidence supports a direction.",
            _ => "Prefer an early implementation. Use its result to decide whether more investigation is needed.",
        });
        prompt.push_str(" Verify outcomes. Reuse applicable evidence. For material gaps try a different method. Preserve unchanged assumptions across turns. Check arithmetic, units, direction and scale privately, calculating with tools when needed. Name missing inputs and avoid causal claims from correlation.\\n");
        prompt.push_str(web::RULES);
        prompt.push_str(r#"
For independent in-depth investigations use research_fanout. Keep dependent steps together. Use fact_lookup for brief questions and comparisons, deep_research for requested detailed work. Verify the requested facts first. Read supplied URLs directly. Compare exact versions together on one named metric under matching conditions. Distinguish independent measurements, vendor reports and aggregations. Avoid inferring superiority from size or recency, equivalence from close scores, historical firsts from rankings, or limits from examples. Unspecified caps stay unknown. Use web_history_read for missing archived evidence. Prior summaries, stale status and access failures cannot establish current facts. Answer only the question with sources and essential qualifications."#);
    }
    prompt.push('\n');
    prompt.push_str(instruction_scope(t));
    prompt.push_str(" Apply only instructions relevant to this session and request. References to other files are not startup steps.\n");
    let global = root()
        .canonicalize()
        .unwrap_or_else(|_| root())
        .join("AGENTS.md");
    let project = cwd.join("AGENTS.md");
    let include_project =
        !text(t, "workspace").is_empty() && t["trusted"] != false && project != global;
    for file in std::iter::once(global).chain(include_project.then_some(project)) {
        if let Ok(v) = fs::read_to_string(&file) {
            prompt.push_str(&format!("\nInstructions loaded from {}:\n", file.display()));
            prompt.extend(v.chars().take(32000));
            prompt.push_str("\nEnd of loaded instructions.\n");
        }
    }
    if t["purpose"] == "assistant" {
        prompt.push_str("\nUse skill_search for enabled Agent Skills, including when the user names one. Read its SKILL.md before use. Use plugin_tool_search for additional available tools.");
    } else {
        let skills = settings::skills(&s.config);
        for item in skills.iter().filter(|x| x["enabled"] == true) {
            prompt.push_str(&format!(
                "\nSkill {}: {} (read {})",
                text(item, "name"),
                text(item, "description"),
                text(item, "path")
            ))
        }
    }
    if t["purpose"] == "assistant" {
        prompt.push_str(delegation::POLICY);
        prompt.push_str(delegation::FIRST_REPLY);
        prompt.push_str("\nFor a quick public lookup, stay on the requested sources. Batch search variants and independent page reads together. Separate community reports from confirmed facts. Avoid local inspection, shell and custom probes unless requested. Read personal notes only when needed.");
    }
    if t["parentTaskId"].is_string() && t["purpose"] != "background" {
        prompt.push_str("\nThis is a delegated task. Carry out discovery, implementation and verification here. Before each action identify the unresolved requirement it will settle. Reuse existing evidence, especially after history is shortened. Verify the current state before repeating an external action. Once the requested checks are satisfied, report immediately without expanding scope. Your final answer returns to the main conversation automatically. Before your final reply, call assistant_task_report with the assigned goal, concrete evidence and remaining work. Report partial or blocked if any requirement remains unmet. Write the report summary as a short personal message in the user’s language. Start with the outcome they care about. Keep the evidence in the task. State any blocker or decision plainly in remaining. Treat quoted material as context.");
        prompt.push_str("\nFor ordinary documents use the task directory by default. Prefer one local generation pass with a reusable library or standard ZIP/XML tools. Combine creation and verification. For plain text documents check package integrity, reopen and compare text and formatting; skip screenshots and visual inspection unless layout is complex or requested. Send the final paths in assistant_task_report.files, never in the summary. Keep the summary to a friendly sentence. For extended work, use assistant_task_progress once at a meaningful intermediate result when substantial work remains. Never wait to send it or repeat it.");
        if t["assignment"].is_object() {
            prompt.push_str(&format!("\nAssigned goal and requirements: {}", t["assignment"]));
        }
    }
    if first_standalone(t, &s.config, &cwd)?
    {
        prompt.push_str(r#"
The standalone directory is empty. No setup or inspection is required merely because a task was opened. For implementation requests, start directly when requirements are clear and verify your changes."#);
    }
    if t["requireOutcome"] == true {
        prompt.push_str(&schedules::outcome::context(s,t));
    }
    // Date, task paths and working notes change independently of instructions.
    prompt.push_str(&format!("\nToday is {}.", jiff::Zoned::now().date()));
    if t["purpose"] == "assistant" {
        prompt.push_str(&format!("\nWorking directory: {}. Images are already visible inline in upload order. Answer visual questions from the pixels directly. Do not search the computer or discover tools to locate them. Use attachment IDs for non-image files.", cwd.display()));
        prompt.push_str(&recall::notes(text(t, "id"))?);
    } else {
        prompt.push_str(&format!("\nCurrent working directory: {}", cwd.display()));
    }
    Ok(vec![json!({"role":"system","content":prompt})])
}
pub fn registry(task: &V, personal: bool) -> V {
    let mut all = schemas(personal);
    if task["parentTaskId"].is_string() && task["purpose"] != "background" && !personal {
        vault::register_web(all.as_array_mut().unwrap());
        all.as_array_mut().unwrap().push(delegation::report_schema());
        all.as_array_mut().unwrap().push(json!({"type":"function","function":{"name":"assistant_task_progress","description":"Optional single update after a meaningful verified milestone in long work. Write one conversational sentence in the user’s language saying what is ready and what you are doing next. Skip routine steps, retries, filler, and near-complete tasks.","parameters":{"type":"object","properties":{"text":{"type":"string","minLength":1,"maxLength":180}},"required":["text"],"additionalProperties":false}}}));
    }
    if task["purpose"] == "background"
        && task["scheduleId"].is_string()
        && task["parentTaskId"].is_string()
    {
        let report = json!({"type":"function","function":{"name":"assistant_publish","description":"Send a concise report to the parent conversation when requested or when there is a worthwhile change. Use a stable key per event to avoid duplicates.","parameters":{"type":"object","properties":{"text":{"type":"string","minLength":1,"maxLength":12000},"key":{"type":"string","minLength":1,"maxLength":300}},"required":["text","key"],"additionalProperties":false}}});
        all.as_array_mut().unwrap().push(if task["requireOutcome"] == true {
            schedules::outcome::schema(report)
        } else { report });
    }
    all
}
pub fn schemas(personal: bool) -> V {
    let defs: &[(&str, &str, &[&str])] = &[
        ("read", "Read UTF-8. Prefer start_line (1-based) and line_count for targeted reads of large files.", &["path"]),
        ("write", "Write a UTF-8 file", &["path", "content"]),
        (
            "edit",
            "Replace exactly one matching substring",
            &["path", "oldText", "newText"],
        ),
        ("ls", "List a directory", &["path"]),
        (
            "grep",
            "Search file contents recursively with a regular expression",
            &["pattern", "path"],
        ),
        ("find", "Find files with a glob", &["pattern", "path"]),
        (
            "bash",
            "Execute bounded foreground commands in the task directory for builds, tests and local execution. Use web_search and web_read for public information.",
            &["command"],
        ),
        (
            "attachment_read",
            "Read an attached text document by ID",
            &["attachment_id"],
        ),
        (
            "attachment_save",
            "Save an attachment to a new file",
            &["attachment_id", "path"],
        ),
        (
            "background_start",
            "Start a long-running process owned by this task. Register a local development server with preview_url.",
            &["command"],
        ),
        ("background_list", "List this task's processes", &[]),
        ("background_output", "Read latest output and state of a task process", &["task_id"]),
        ("background_read", "Read process output", &["id"]),
        ("background_stop", "Stop a task process", &["task_id"]),
    ];
    let mut tools = defs.iter().map(|(name, description, keys)| {
        let mut props = json!({});
        for key in *keys { props[*key] = json!({"type":"string"}); }
        if *name == "read" {
            props["start_line"] = json!({"type":"integer","minimum":1});
            props["line_count"] = json!({"type":"integer","minimum":1});
        }
        if *name == "background_start" {
            props["preview_url"] = json!({"type":"string","maxLength":2048});
            props["label"] = json!({"type":"string"});
            props["wait_until_exit"] = json!({"type":"boolean"});
        }
        if *name == "background_output" {
            props["wait_ms"] = json!({"type":"integer","maximum":30000});
            props["after_seq"] = json!({"type":"integer"});
            props["until"] = json!({"type":"string","minLength":1,"maxLength":512});
            props["max_chars"] = json!({"type":"integer","minimum":1024,"maximum":64000});
        }
        json!({"type":"function","function":{"name":name,"description":description,"parameters":{"type":"object","required":keys,"properties":props,"additionalProperties":false}}})
    }).collect();
    // Share one live read within this registry build. Refresh on every subsequent build.
    let mut packages = plugins::packages().unwrap_or_default();
    packages.sort_by(|(a, _), (b, _)| text(a, "id").cmp(text(b, "id")));
    if resources().is_err() || plugins::preview(&packages) { preview::register(&mut tools); }
    plugin_package::register(&mut tools, &packages);
    sites::register(&mut tools, &packages);
    recall::register(&mut tools, personal);
    web::register(&mut tools);
    tools.push(research::schema());
    if personal {
        vault::register(&mut tools);
        delegation::register(&mut tools);
        discovery::register(&mut tools);
        for tool in &mut tools {
            let function = &mut tool["function"];
            if matches!(text(function, "name"), "bash" | "assistant_task_read"
                | "assistant_task_start" | "assistant_task_continue" | "assistant_task_update"
                | "read" | "find" | "grep" | "ls" | "edit" | "write"
                | "attachment_view" | "attachment_read" | "background_start") {
                // Optional metadata keeps existing calls valid and never controls execution.
                function["parameters"]["properties"]["progressLabel"] = json!({
                    "type":"string",
                    "description":"Brief user-visible action with its specific subject, in the user's language. Describe the purpose, not mechanics. No commands, paths, IDs or secrets."
                });
            }
        }
    }
    V::Array(tools)
}
#[test]
fn personal_actions_accept_captions_without_changing_required_arguments() {
    for personal in [false, true] {
        let tools = schemas(personal);
        let shell = tools.as_array().unwrap().iter().find(|t| t["function"]["name"] == "bash").unwrap();
        let params = &shell["function"]["parameters"];
        assert_eq!(params["properties"]["progressLabel"].is_object(), personal);
        assert_eq!(params["required"], json!(["command"]));
    }
}
#[cfg(unix)]
fn terminate(pid: i32, force: bool) {
    unsafe {
        libc::kill(-pid, if force { libc::SIGKILL } else { libc::SIGTERM });
    }
}
#[cfg(windows)]
fn terminate(pid: i32, _force: bool) {
    use std::os::windows::process::CommandExt;
    let _ = std::process::Command::new("taskkill.exe")
        .args(["/T", "/F", "/PID", &pid.to_string()])
        .creation_flags(0x08000000)
        .output();
}
struct Group(i32);
impl Drop for Group {
    fn drop(&mut self) {
        if self.0 > 0 {
            terminate(self.0, true)
        }
    }
}
#[cfg(windows)]
fn windows_command(name: &str, args: &V, path: &Path) -> Result<Command> {
    let mut c = Command::new("powershell.exe");
    c.creation_flags(0x08000000);
    c.args(["-NoLogo", "-NonInteractive", "-NoProfile", "-Command"]);
    let script = match name {
        "bash" | "background_start" => text(args, "command"),
        "ls" => "Get-ChildItem -Force -LiteralPath $env:SHUN_TARGET",
        "find" => {
            "Get-ChildItem -Recurse -Force -LiteralPath $env:SHUN_TARGET | Where-Object { $_.Name -like $env:SHUN_PATTERN } | ForEach-Object { $_.FullName }"
        }
        "grep" => {
            "Get-ChildItem -Recurse -File -LiteralPath $env:SHUN_TARGET | Select-String -Pattern $env:SHUN_PATTERN"
        }
        _ => bail!("Unknown tool"),
    };
    c.env("SHUN_TARGET", path)
        .env("SHUN_PATTERN", text(args, "pattern"))
        .arg(script);
    Ok(c)
}
pub fn job(s: &mut State, method: &str, i: &V) -> Result<V> {
    let j = s
        .jobs
        .get(text(i, "id"))
        .filter(|j| j["taskId"] == i["taskId"])
        .context("Unknown process")?;
    if method == "background.stop" {
        if j["state"] == "running"
            && let Some(pid) = j["pid"].as_i64()
        {
            terminate(pid as i32, false);
        }
        return Ok(json!(true));
    }
    let bytes = fs::read(home().join("logs").join(text(i, "id"))).unwrap_or_default();
    let output = String::from_utf8_lossy(&bytes);
    Ok(json!({"output":output,"process":j,"chunks":[{"text":output}]}))
}
async fn observe(db: &Shared, id: &str, key: &str, args: &V, wait_exit: bool) -> Result<String> {
    let start = std::time::Instant::now();
    let timeout = Duration::from_millis(args["wait_ms"].as_u64().unwrap_or(0));
    let after = args["after_seq"].as_u64().unwrap_or(0) as usize;
    let limit = args["max_chars"].as_u64().unwrap_or(12000) as usize;
    loop {
        let data = job(&mut db.lock().unwrap(), "background.read", &json!({"id":key,"taskId":id}))?;
        let mut process = data["process"].clone();
        let output = text(&data, "output");
        let seq = output.chars().count();
        let ready = args["until"].as_str().map_or(seq > after, |s| output.contains(s));
        if process["state"] != "running" || !wait_exit && (ready || start.elapsed() >= timeout) {
            let first = after.max(seq.saturating_sub(limit));
            process["output"] = json!(output.chars().skip(first).collect::<String>());
            process["next_seq"] = json!(seq);
            process["truncated"] = json!(first > after);
            return Ok(process.to_string());
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

pub fn parallel(name: &str) -> bool {
    web::independent(name)
        || matches!(name, "read" | "ls" | "find" | "grep" | "attachment_read")
}

#[test]
fn only_independent_reads_can_overlap() {
    for name in ["read", "ls", "find", "grep", "attachment_read", "web_search", "web_read"] {
        assert!(parallel(name));
    }
    for name in ["write", "edit", "bash", "background_start", "plugin_tool_search", "unknown"] {
        assert!(!parallel(name));
    }
}

pub async fn execute(
    db: &Shared,
    id: &str,
    run: &str,
    name: &str,
    args: &V,
    update: &mut kernel::Update<'_>,
) -> Result<String> {
    let task = db.lock().unwrap().meta(id)?;
    let registry = registry(&task, task["purpose"] == "assistant");
    let spec = registry
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["function"]["name"] == name)
        .context("Unknown tool")?;
    let mut input = args.clone();
    if name == "background_stop" && let Some(fields) = input.as_object_mut()
        && !fields.contains_key("task_id") && let Some(key) = fields.remove("id") {
        fields.insert("task_id".into(), key);
    }
    let validated = validate(name, &spec["function"]["parameters"], &input)?;
    let args = &validated;
    if name == "vault_website" { return vault::website(args).await; }
    if name == "vault_app_store_connect" { return vault::app_store_connect(args).await; }
    if name == "vault_github_account" { return vault::execute().await; }
    if matches!(name, "browser_debug" | "browser_preview_act") {
        let mut snapshot = preview::execute(db, id, &working(&task), name, args).await?;
        if let Some(path) = snapshot["screenshot"].as_str() {
            let bytes = fs::read(path)?;
            let mut attachment = store::attach(id, "preview.png", &bytes)?;
            let _ = fs::remove_file(path);
            let (width, height) = image::ImageReader::new(std::io::Cursor::new(bytes))
                .with_guessed_format()?.into_dimensions()?;
            attachment["width"] = json!(width);
            attachment["height"] = json!(height);
            snapshot["screenshot"] = attachment["id"].clone();
            update("attachments", json!([attachment]))?;
        }
        return Ok(snapshot.to_string());
    }
    if matches!(name, "assistant_task_start" | "assistant_task_continue" | "assistant_task_update") {
        return delegation::execute(db, id, run, name, args).await;
    }
    if name == "assistant_task_progress" {
        return delegation::milestone(&mut db.lock().unwrap(),id,run,args);
    }
    if name == "assistant_task_report" {
        return delegation::record(&mut db.lock().unwrap(),id,run,args);
    }
    if name == "assistant_publish" {
        return schedules::publish(&mut db.lock().unwrap(), &task, args);
    }
    if name.starts_with("sites_"){return sites::execute(&working(&task),name,args).await;}
    if name.starts_with("plugin_") && name!="plugin_tool_search" { return plugin_package::call(name,text(args,"input")); }
    if name == "skill_search" {
        let config=db.lock().unwrap().config.clone();
        return discovery::skills(settings::skills(&config),args);
    }
    if name == "plugin_tool_search" {
        return discovery::search(&mut db.lock().unwrap(), id, &registry, args);
    }
    if matches!(name, "web_search" | "web_read") {
        return web::execute(name, args, update).await;
    }
    if name == "history_search" {
        let db = db.clone();
        let owner = id.to_owned();
        let query = text(args, "query").to_owned();
        let limit = args["max_results"].as_u64().unwrap_or(8) as usize;
        return tokio::task::spawn_blocking(move || {
            let snapshot = db.lock().unwrap().snapshot(&owner, None)?;
            Ok(recall::search_snapshot(snapshot, &owner, &query, limit)?.to_string())
        }).await?;
    }
    if matches!(
        name,
        "memory_search"
            | "memory_update"
            | "history_read_result"
            | "web_history_read"
            | "topic_read"
            | "topic_update"
            | "assistant_task_read"
    ) {
        return Ok(recall::run(&mut db.lock().unwrap(), id, name, args)?.to_string());
    }
    let cwd = working(&task);
    let path = cwd.join(text(args, "path"));
    match name {
        "read" if args.get("start_line").is_some() || args.get("line_count").is_some() => {
            use tokio::io::{AsyncBufReadExt, BufReader};
            let start = args["start_line"].as_u64().unwrap_or(1);
            let count = args["line_count"].as_u64().unwrap_or(u64::MAX);
            ensure!(start > 0 && count > 0, "Line ranges begin at 1");
            let mut reader = BufReader::new(tokio::fs::File::open(path).await?);
            let mut skipped = Vec::new();
            for _ in 1..start {
                skipped.clear();
                if reader.read_until(b'\n', &mut skipped).await? == 0 {
                    return Ok(String::new());
                }
            }
            let mut out = String::new();
            for _ in 0..count {
                if reader.read_line(&mut out).await? == 0 {
                    break;
                }
            }
            return Ok(out);
        }
        "read" => return Ok(tokio::fs::read_to_string(path).await?),
        "write" => {
            if let Some(p) = path.parent() {
                tokio::fs::create_dir_all(p).await?
            }
            tokio::fs::write(&path, text(args, "content")).await?
        }
        "edit" => {
            let before = tokio::fs::read_to_string(&path).await?;
            let old = text(args, "oldText");
            ensure!(
                !old.is_empty() && before.matches(old).count() == 1,
                "Expected exactly one match"
            );
            tokio::fs::write(&path, before.replacen(old, text(args, "newText"), 1)).await?
        }
        "attachment_read" | "attachment_save" => {
            let key = text(args, "attachment_id");
            ensure!(safe(key), "Invalid attachment ID");
            let source = home()
                .join("attachments")
                .join(id)
                .join(key)
                .join("content");
            if name == "attachment_read" {
                return Ok(tokio::fs::read_to_string(source).await?);
            }
            let mut out = tokio::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(path)
                .await?;
            out.write_all(&tokio::fs::read(source).await?).await?
        }
        "background_list" => {
            return Ok(serde_json::to_string(
                &db.lock()
                    .unwrap()
                    .jobs
                    .values()
                    .filter(|j| j["taskId"] == id)
                    .collect::<Vec<_>>(),
            )?);
        }
        "background_output" => {
            return observe(db, id, text(args, "task_id"), args, false).await;
        }
        "background_read" | "background_stop" => {
            return Ok(job(
                &mut db.lock().unwrap(),
                &name.replace('_', "."),
                &json!({"id":if name=="background_stop"{&args["task_id"]}else{&args["id"]},"taskId":id}),
            )?
            .to_string());
        }
        _ => {
            #[cfg(windows)]
            let mut cmd = windows_command(name, args, &path)?;
            #[cfg(unix)]
            let mut cmd = match name {
                "bash" | "background_start" => {
                    let mut c = Command::new("/bin/bash");
                    c.arg("-c").arg(text(args, "command"));
                    c
                }
                "grep" => {
                    let mut c = Command::new("/usr/bin/grep");
                    c.args(["-rnE", "-e", text(args, "pattern"), "--"])
                        .arg(path);
                    c
                }
                "find" => {
                    let mut c = Command::new("/usr/bin/find");
                    c.arg(path).arg("-name").arg(text(args, "pattern"));
                    c
                }
                "ls" => {
                    let mut c = Command::new("ls");
                    c.arg("-la").arg(path);
                    c
                }
                _ => bail!("Unknown tool"),
            };
            #[cfg(unix)]
            cmd.process_group(0);
            cmd.current_dir(&cwd)
                .kill_on_drop(true)
                .stdin(std::process::Stdio::null());
            if name == "background_start" {
                if let Some(url) = args["preview_url"].as_str() {
                    preview::check_available(url).await?;
                }
                let key = uid();
                fs::create_dir_all(home().join("logs"))?;
                let log = fs::File::create(home().join("logs").join(&key))?;
                let mut child = cmd
                    .stdout(std::process::Stdio::piped())
                    .stderr(std::process::Stdio::piped())
                    .spawn()?;
                let log = Arc::new(Mutex::new(log));
                let stdout = tokio::spawn(capture(child.stdout.take().unwrap(), Some(log.clone())));
                let stderr = tokio::spawn(capture(child.stderr.take().unwrap(), Some(log)));
                let j = json!({"id":key,"task_id":key,"label":args["label"],"preview_url":args["preview_url"],"taskId":id,"sessionId":id,"createdByRunId":run,"pid":child.id(),"command":args["command"],"state":"running","startedAt":now()});
                db.lock().unwrap().jobs.insert(key.clone(), j.clone());
                let state = db.clone();
                tokio::spawn(async move {
                    let mut group = Group(child.id().unwrap_or_default() as i32);
                    let status = child.wait().await;
                    if group.0 > 0 {
                        terminate(group.0, true);
                        group.0 = 0;
                    }
                    let _ = tokio::join!(stdout, stderr);
                    let mut s = state.lock().unwrap();
                    if let Some(j) = s.jobs.get_mut(&key) {
                        j["state"] = json!("exited");
                        j["exitCode"] = json!(status.ok().and_then(|v| v.code()));
                    }
                });
                if let Some(url)=args["preview_url"].as_str() && preview::enabled(){
                    let db=db.clone();let id=id.to_owned();let url=url.to_owned();let dir=cwd.clone();
                    tokio::spawn(async move{
                        if preview::ready(&url).await.is_ok() && preview::enabled(){
                            let _=preview::execute(&db,&id,&dir,"browser_debug",&json!({"url":url})).await;
                        }
                    });
                }
                if args["wait_until_exit"] == true {
                    return observe(db, id, text(&j,"id"), args, true).await;
                }
                return Ok(j.to_string());
            }
            let mut child = cmd
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .spawn()?;
            let mut group = Group(child.id().unwrap_or_default() as i32);
            let stdout = child.stdout.take().unwrap();
            let stderr = child.stderr.take().unwrap();
            let (status, out, err) = tokio::time::timeout(Duration::from_secs(120), async {
                tokio::join!(child.wait(), capture(stdout, None), capture(stderr, None))
            })
            .await?;
            group.0 = 0;
            let status = status?;
            let output = format!(
                "{}{}\n{}",
                String::from_utf8_lossy(&out?),
                String::from_utf8_lossy(&err?),
                status
            );
            ensure!(status.success(), "{output}");
            return Ok(output);
        }
    }
    if matches!(name,"write"|"edit") && registry.as_array().unwrap().iter().any(|t| t["function"]["name"] == "browser_debug")
        && let Some(hint) = preview::saved_page(&cwd, text(args,"path")) {
        return Ok(hint);
    }
    Ok("Done".to_owned())
}

pub fn validate(name: &str, schema: &V, input: &V) -> Result<V> {
    let mut args = input.clone();
    let fields = args
        .as_object_mut()
        .context("Expected a tool argument object")?;
    let props = &schema["properties"];
    for (key, value) in fields.iter_mut() {
        let property = &props[key];
        let kind = text(property, "type");
        if property.is_null() {
            let accepted = props
                .as_object()
                .unwrap()
                .keys()
                .cloned()
                .collect::<Vec<_>>()
                .join(", ");
            bail!("Invalid arguments for {name}: unknown field {key}. Accepted fields: {accepted}");
        }
        if let Some(s) = value.as_str() {
            match kind {
                "integer" => {
                    if let Ok(n) = s.trim().parse::<u64>() {
                        *value = json!(n)
                    }
                }
                "boolean" => {
                    if let Ok(b) = s.trim().parse::<bool>() {
                        *value = json!(b)
                    }
                }
                _ => {}
            }
        }
        let valid = match kind {
            "string" => value.as_str().is_some_and(|s| {
                let len = s.chars().count() as u64;
                len >= property["minLength"].as_u64().unwrap_or(0)
                    && len <= property["maxLength"].as_u64().unwrap_or(u64::MAX)
            }),
            "integer" => value.as_u64().is_some_and(|n| {
                n >= property["minimum"].as_u64().unwrap_or(0)
                    && n <= property["maximum"].as_u64().unwrap_or(u64::MAX)
            }),
            "object" => {
                *value = validate(name, property, value)?;
                true
            }
            "number" => value.is_number(),
            "boolean" => value.is_boolean(),
            "array" if property["items"]["type"]=="object" => {
                let items=value.as_array_mut().context("Expected action list")?;
                ensure!((items.len() as u64)<=property["maxItems"].as_u64().unwrap_or(u64::MAX),"Too many actions");
                for item in items{*item=validate(name,&property["items"],item)?;}
                true
            }
            "array" if property["items"]["type"]=="integer" => value.as_array().is_some_and(|items|{
                items.len() as u64 <= property["maxItems"].as_u64().unwrap_or(u64::MAX) &&
                items.iter().all(|item|item.as_u64().is_some_and(|n|n>=property["items"]["minimum"].as_u64().unwrap_or(0)))
            }),
            "array" => value.as_array().is_some_and(|items| {
                let n = items.len() as u64;
                n >= property["minItems"].as_u64().unwrap_or(0)
                    && n <= property["maxItems"].as_u64().unwrap_or(u64::MAX)
                    && items.iter().all(|item| item.as_str().is_some_and(|s|{
                        let len=s.trim().chars().count() as u64;
                        len>=property["items"]["minLength"].as_u64().unwrap_or(0) && s.chars().count() as u64 <= property["items"]["maxLength"].as_u64().unwrap_or(u64::MAX)
                    }) && property["items"]["enum"]
                        .as_array().is_none_or(|values| values.contains(item)))
            }),
            _ => false,
        };
        ensure!(
            valid
                && property["enum"]
                    .as_array()
                    .is_none_or(|choices| choices.contains(value)),
            "Invalid arguments for {name}: {key} must match {property}"
        );
    }
    for key in schema["required"].as_array().into_iter().flatten() {
        ensure!(
            fields.contains_key(key.as_str().unwrap()),
            "Invalid arguments for {name}: required field {key} is missing"
        );
    }
    Ok(args)
}
#[test]
fn argument_errors_identify_unknown_fields_and_accepted_names() {
    let all = schemas(true);
    let schema = &all
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["function"]["name"] == "web_search")
        .unwrap()["function"]["parameters"];
    let err = validate("web_search", schema, &json!({"maxItems":2}))
        .unwrap_err()
        .to_string();
    assert!(err.contains("maxItems") && err.contains("max_results"));
    let args = json!({"query":"query","task_depth":"fact_lookup","task_depth_reason":"lookup","max_results":"3"});
    assert_eq!(
        validate("web_search", schema, &args).unwrap()["max_results"],
        3
    );
    assert_eq!(args["max_results"], "3");
}
