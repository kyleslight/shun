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
pub fn context(s: &State, t: &V) -> Result<Vec<V>> {
    let cwd = working(t);
    if text(t, "workspace").is_empty() {
        fs::create_dir_all(&cwd)?
    }
    ensure!(cwd.is_dir(), "Project directory unavailable");
    let mut prompt = if t["purpose"] == "assistant" {
        format!(
            "{}\nWorking directory: {}. Read attached files by attachment ID.",
            recall::context(text(t, "id"))?,
            cwd.display()
        )
    } else {
        "You are Shun, a coding assistant. Use the available tools to carry out the user's requests. Report errors accurately. Read attached files by their attachment IDs.".to_owned()
    };
    if preview::enabled() {
        prompt.push_str("\nBrowser Preview is ready. For development servers use background_start with preview_url. For standalone HTML, browser_debug serves the path on a local port. Both browser_debug and browser_preview_act accept steps. Batch known sequences when later actions do not depend on interpreting earlier results. Continue on the same page with browser_preview_act to keep state. Time advances between calls. Inspect intermediate and final states, screenshots, console and network evidence as appropriate. A changed canvas fingerprint shows pixels changed, not that behavior is correct. No shell browser setup or dependency probing is needed.");
    }
    prompt.push_str(&format!("\nToday is {}. Write progress narration and final answers in the user’s language. Follow the user’s requested scope. Give simple questions a brief direct answer, with only the detail needed to resolve them. Use the listed capabilities directly. For implementation, inspect only what is needed for the next change. In an empty workspace start with a small working version, then test and refine it. Group independent reads. Avoid repeating directory checks or probing dependencies before a concrete need. Load a relevant Skill on demand by reading its listed SKILL.md. Use its documented entry points, and consult additional references only when they resolve a specific question.\n",jiff::Zoned::now().date()));
    prompt.push_str(match text(&s.config, "executionStrategy") {
        "fast" => "Group independent work and avoid duplicate setup.",
        "deliberate" => "Inspect relevant contracts and call paths before editing, then implement once the evidence supports a direction.",
        _ => "Prefer an early implementation. Use its result to decide whether more investigation is needed.",
    });
    prompt.push_str(" Match the implementation to the project and requested quality. Verify the requested behavior, relevant edge cases and regressions. Investigate unexpected results, fix defects and rerun affected checks. Reuse valid evidence and report any unverified behavior accurately.\n");
    prompt.push_str(web::RULES);
    prompt.push_str("\nWhen a research question splits into independent lines of inquiry — different entities, sources, or interpretations that do not depend on each other — use research_fanout to pursue them at once: each explorer gets its own context and the same web tools, and returns findings rather than its reading. Keep a single line in this conversation when the lines depend on one another.");
    prompt.push_str(r#"

For an ordinary factual lookup or brief comparison:
- When the answer depends on external facts, first retrieve evidence for the complete requested outcome. Analyze the answer after retrieval. Do not substitute remembered specifications or estimates for missing evidence.
- Scale the answer to the question, with supporting source links and all essential conditions and uncertainty. Answer only the question asked; omit related prices, history, specifications, recommendations, tables and recaps.
- Plan the smallest complete evidence check. Start a comparison with one focused search containing both exact names and versions together. Prefer a shared measurement over separate product descriptions. Read supplied or already discovered source URLs directly.
- Successful pages in web_search are already fetched evidence. Use them when they answer the question. Retrieve again only for a specific missing fact or contradiction that could change the answer; do not add dimensions to the comparison or reopen a source merely to validate its citation.
- Name the measurement supporting a comparison and distinguish independent tests from vendor reports or aggregations. Size, positioning and release date do not establish superiority. Close scores alone do not establish statistical equivalence; do not invent error bars or a historical first from a current ranking. If comparable evidence is absent, state what the checked sources support and what remains undecided.
- Earlier assistant summaries are not verified sources. When original web text is archived, use web_history_read to check a needed detail or condition that is absent from retained fetched evidence.
- Preserve exact entities, versions, units and conditions. Free does not mean unlimited. An unspecified cap stays unspecified. Distinguish measured conditions from general limits and recommendations. Failed access or an old pending status does not establish current absence. Report bounded uncertainty instead of searching for universal proof.
Select fact_lookup for this scope; reserve deep_research for a requested detailed investigation or comprehensive report. Keep all required evidence checks even when the final answer is short."#);
    let global = root()
        .canonicalize()
        .unwrap_or_else(|_| root())
        .join("AGENTS.md");
    let project = cwd.join("AGENTS.md");
    let include_project =
        !text(t, "workspace").is_empty() && t["trusted"] != false && project != global;
    for file in std::iter::once(global).chain(include_project.then_some(project)) {
        if let Ok(v) = fs::read_to_string(file) {
            prompt.push('\n');
            prompt.extend(v.chars().take(32000))
        }
    }
    let skills = settings::skills(&s.config);
    for item in skills.iter().filter(|x| x["enabled"] == true) {
        prompt.push_str(&format!(
            "\nSkill {}: {} (read {})",
            text(item, "name"),
            text(item, "description"),
            text(item, "path")
        ))
    }
    if t["purpose"] == "assistant" {
        prompt.push_str("\nFor self-contained public fact questions, go straight to web evidence. Look up personal notes only when personal information is needed. When independent parts need different sources and follow-up reading, start research_fanout in your first call. For multiple variants of one lookup, send one web_search with queries. Group independent page reads in urls and issue independent search and read calls in the same turn.");
    }
    if first_standalone(t, &s.config, &cwd)?
    {
        prompt.push_str(r#"
The standalone directory is confirmed empty. Avoid redundant directory scans. Choose an implementation structure appropriate for the task. Begin directly when the requirements are clear. Use relevant skills and tools as needed. Apply the same quality and verification standards as in an existing project."#);
    }
    // Keep the per-task directory after the reusable instructions and catalog.
    if t["purpose"] != "assistant" {
        prompt.push_str(&format!("\nCurrent working directory: {}", cwd.display()));
    }
    Ok(vec![json!({"role":"system","content":prompt})])
}
pub fn registry(task: &V, personal: bool) -> V {
    let mut all = schemas(personal);
    if task["purpose"] == "background"
        && task["scheduleId"].is_string()
        && task["parentTaskId"].is_string()
    {
        all.as_array_mut().unwrap().push(json!({"type":"function","function":{"name":"assistant_publish","description":"Send a concise report to the parent conversation when requested or when there is a worthwhile change. Use a stable key per event to avoid duplicates.","parameters":{"type":"object","properties":{"text":{"type":"string","minLength":1,"maxLength":12000},"key":{"type":"string","minLength":1,"maxLength":300}},"required":["text","key"],"additionalProperties":false}}}));
    }
    all
}
pub fn schemas(personal: bool) -> V {
    let defs: &[(&str, &str, &[&str])] = &[
        ("read", "Read a UTF-8 file", &["path"]),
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
        discovery::register(&mut tools);
    }
    V::Array(tools)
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
    if name == "assistant_publish" {
        return schedules::publish(&mut db.lock().unwrap(), &task, args);
    }
    if name.starts_with("sites_"){return sites::execute(&working(&task),name,args).await;}
    if name.starts_with("plugin_") && name!="plugin_tool_search" { return plugin_package::call(name,text(args,"input")); }
    if name == "plugin_tool_search" {
        return discovery::search(&mut db.lock().unwrap(), id, &registry, args);
    }
    if matches!(name, "web_search" | "web_read") {
        return web::execute(name, args, update).await;
    }
    if matches!(
        name,
        "memory_search"
            | "memory_update"
            | "history_search"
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
            "array" => value.as_array().is_some_and(|items| {
                let n = items.len() as u64;
                n >= property["minItems"].as_u64().unwrap_or(0)
                    && n <= property["maxItems"].as_u64().unwrap_or(u64::MAX)
                    && items.iter().all(|item| item.is_string() && property["items"]["enum"]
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
