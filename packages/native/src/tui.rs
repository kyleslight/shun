use super::*;
use crossterm::{
    cursor,
    event::{self, Event, KeyCode as K, KeyEventKind, KeyModifiers as M},
    execute, terminal as term,
};
use std::io::{self, IsTerminal, Write};
use unicode_width::UnicodeWidthChar;

const HELP:&str="Shun   ·   Enter send   ·   Alt+Enter newline   ·   PgUp/PgDn scroll   ·   Ctrl+D detach
/trust yes|no  /tasks  /resume ID  /new  /name TITLE  /session  /assistant  /memory  /activity
/connect URL MODEL  /providers  /model PROVIDER_ID MODEL  /skills  /processes
/attach PATH  /paste  /images clear  /stop  /continue  /steer TEXT  /queue TEXT  /interrupt TEXT  /quit";

fn rows(v: &V) -> impl DoubleEndedIterator<Item = &V> {
    v.as_array().into_iter().flatten()
}
fn clean(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control() || *c == '\n')
        .collect()
}
fn list(v: &V) -> String {
    rows(v)
        .map(|t| format!("{}  {}", text(t, "id"), text(t, "title")))
        .collect::<Vec<_>>()
        .join("\n")
}
async fn configure(endpoint: &str, model: &str) -> Result<V> {
    ensure!(!model.is_empty(), "Specify endpoint and model");
    let v=call("provider.save",json!({"name":model,"endpoint":endpoint,"apiKey":env::var("SHUN_API_KEY").unwrap_or_default()})).await?;
    let id = &rows(&v["providers"]).next_back().context("No provider")?["id"];
    call("model.select", json!({"providerId":id,"model":model})).await
}
async fn attach_file(id: &str, path: &Path) -> Result<V> {
    ensure!(path.metadata()?.len() <= 20_000_000, "File too large");
    call("attachment.add",json!({"taskId":id,"name":path.file_name().and_then(|s|s.to_str()),"data":B64.encode(fs::read(path)?)})).await
}
async fn clipboard(id: &str) -> Result<V> {
    let path = env::temp_dir().join(format!("{}.png", uid()));
    #[cfg(target_os="windows")]
    let result = std::process::Command::new("powershell.exe")
        .env("SHUN_CLIPBOARD_PNG", &path)
        .args(["-NoProfile","-NonInteractive","-STA","-Command",r#"$ErrorActionPreference='Stop'; Add-Type -AssemblyName System.Windows.Forms; $img=[Windows.Forms.Clipboard]::GetImage(); if (!$img) {exit 1}; $img.Save($env:SHUN_CLIPBOARD_PNG,[Drawing.Imaging.ImageFormat]::Png)"#])
        .output()?;
    #[cfg(not(any(target_os = "macos", windows)))]
    let result = {
        let result = std::process::Command::new("wl-paste")
            .args(["--type", "image/png"])
            .output()
            .or_else(|_| {
                std::process::Command::new("xclip")
                    .args(["-selection", "clipboard", "-t", "image/png", "-o"])
                    .output()
            })?;
        if result.status.success() {
            ensure!(
                result.stdout.starts_with(b"\x89PNG\r\n\x1a\n"),
                "No PNG image on clipboard"
            );
            fs::write(&path, &result.stdout)?;
        }
        result
    };
    #[cfg(target_os = "macos")]
    let result = std::process::Command::new("/usr/bin/osascript")
        .args([
            "-e",
            r#"on run argv
set f to open for access (POSIX file (item 1 of argv)) with write permission
try
write (the clipboard as «class PNGf») to f
on error
close access f
error "No image"
end try
close access f
end run"#,
        ])
        .arg(&path)
        .output()?;
    let out = if result.status.success() {
        attach_file(id, &path).await
    } else {
        Err(anyhow::anyhow!("No PNG image on clipboard"))
    };
    let _ = fs::remove_file(path);
    out
}
pub async fn run(args: Vec<String>) -> Result<()> {
    let mut args = args.into_iter();
    let mut id = String::new();
    let mut workspace = env::current_dir()?;
    let mut resume = false;
    let mut words = vec![];
    let mut json_out = false;
    let mut wait = false;
    let mut mode = "steer";
    let mut files = vec![];
    while let Some(x) = args.next() {
        match x.as_str() {
            "--version" | "-V" => {
                println!("Shun {}", env!("SHUN_BUNDLE_VERSION"));
                return Ok(());
            }
            "--help" | "-h" => {
                println!(
                    "shun [directory] [-c | -r ID] [--no-workspace]\nshun tasks | connect URL MODEL | service status|stop\nshun run|send|status|watch|stop|continue [--task ID] [--json] [--wait] [--file PATH] [MESSAGE]\n{HELP}"
                );
                return Ok(());
            }
            "--task" | "-r" | "--resume" => id = args.next().context("Task ID required")?,
            "--workspace" | "-w" => {
                workspace = PathBuf::from(args.next().context("Directory required")?)
            }
            "--no-workspace" => workspace = PathBuf::new(),
            "-c" | "--continue" => resume = true,
            "--json" => json_out = true,
            "--wait" => wait = true,
            "--queue" => mode = "followUp",
            "--interrupt" => mode = "interrupt",
            "--file" | "--attach" => files.push(args.next().context("File required")?),
            "--message-file" => {
                words.push(fs::read_to_string(args.next().context("File required")?)?)
            }
            "--" => {
                words.extend(args);
                break;
            }
            _ if x.starts_with('-') => bail!("Unknown option {x}"),
            _ => words.push(x),
        }
    }
    let cmd = words.first().map(String::as_str).unwrap_or_default();
    match cmd {
        "tasks" => {
            let v = call("task.list", json!({})).await?;
            println!(
                "{}",
                if json_out {
                    v.to_string()
                } else {
                    clean(&list(&v))
                }
            );
            return Ok(());
        }
        "connect" => {
            configure(
                words.get(1).context("URL required")?,
                words.get(2).context("Model required")?,
            )
            .await?;
            return Ok(());
        }
        "assistant" => id = text(&call("assistant.open", json!({})).await?, "id").into(),
        "status" | "stop" | "interrupt" | "watch" | "continue" if id.is_empty() => {
            id = words.get(1).context("Specify --task ID")?.clone()
        }
        "run" | "send" | "status" | "stop" | "interrupt" | "watch" | "continue" | "" => {}
        path => workspace = path.into(),
    }
    if !workspace.as_os_str().is_empty() {
        workspace = workspace.canonicalize()?
    }
    let interactive = !matches!(
        cmd,
        "run" | "send" | "status" | "stop" | "interrupt" | "watch" | "continue"
    );
    ensure!(
        !interactive || io::stdin().is_terminal(),
        "Use shun run MESSAGE outside a terminal"
    );
    if resume {
        let all = call("task.list", json!({})).await?;
        id = text(
            rows(&all)
                .find(|x| x["workspace"] == json!(workspace))
                .context("No conversation in this workspace")?,
            "id",
        )
        .into()
    }
    let message = if cmd == "continue" {
        "Continue".to_string()
    } else {
        words.get(1..).unwrap_or_default().join(" ")
    };
    if matches!(cmd, "run" | "send") {
        ensure!(
            !message.trim().is_empty() || !files.is_empty(),
            "Enter a message"
        )
    }
    if id.is_empty() {
        id = text(
            &call("task.create", json!({"workspace":workspace})).await?,
            "id",
        )
        .into()
    }
    if interactive {
        return screen(id).await;
    }
    let target = json!({"taskId":id});
    if matches!(cmd, "interrupt" | "stop") {
        println!("{}", call("task.stop", target).await?);
        return Ok(());
    }
    let mut v = call("task.events", json!({"taskId":id,"after":u64::MAX})).await?;
    if cmd == "status" {
        println!("{}", v["task"]);
        return Ok(());
    }
    let mut seq = v["sequence"].as_u64().unwrap_or_default();
    if cmd != "watch" {
        let mut attachments = vec![];
        for f in files {
            attachments.push(attach_file(&id, Path::new(&f)).await?["id"].clone())
        }
        let mut receipt = call(
            "task.input",
            json!({"taskId":id,"text":message,"mode":mode,"attachments":attachments}),
        )
        .await?;
        receipt["taskId"] = json!(id);
        if json_out {
            println!("{receipt}")
        } else {
            eprintln!("Task {id}")
        }
        if cmd == "send" && !wait {
            return Ok(());
        }
    }
    loop {
        v = call("task.events", json!({"taskId":id,"after":seq})).await?;
        for row in rows(&v["events"]) {
            let e = &row["payload"]["event"];
            if json_out {
                println!("{row}")
            } else if e["type"] == "delta" {
                print!("{}", clean(text(e, "text")));
                io::stdout().flush()?
            }
            if e["type"] == "error" {
                bail!("{}", clean(text(e, "text")))
            }
            if e["type"] == "cancelled" {
                bail!("Stopped")
            }
        }
        seq = v["sequence"].as_u64().unwrap_or_default();
        if !v["activeRun"].is_string() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(120)).await
    }
    if !json_out {
        println!()
    }
    Ok(())
}

struct Restore;
impl Drop for Restore {
    fn drop(&mut self) {
        let _ = execute!(
            io::stdout(),
            cursor::Show,
            event::DisableBracketedPaste,
            term::LeaveAlternateScreen
        );
        let _ = term::disable_raw_mode();
    }
}
struct Ui {
    id: String,
    view: V,
    files: Vec<V>,
    notice: String,
    scroll: usize,
}
impl Ui {
    async fn submit(&mut self, line: &str) -> Result<()> {
        let (cmd, arg) = line.split_once(' ').unwrap_or((line, ""));
        let id = &self.id;
        let target = json!({"taskId":id});
        self.notice = match cmd {
            "/help" => HELP.into(),
            "/trust" => {
                ensure!(matches!(arg, "yes" | "no"), "Use /trust yes or /trust no");
                call("task.trust", json!({"taskId":id,"trusted":arg=="yes"})).await?;
                "Updated project trust".into()
            }
            "/tasks" => list(&call("task.list", json!({})).await?),
            "/session" => self.view["task"].to_string(),
            "/resume" | "/assistant" | "/new" | "/clear" => {
                let next = match cmd {
                    "/resume" => arg.to_owned(),
                    "/assistant" => {
                        text(&call("assistant.open", json!({})).await?, "id").to_owned()
                    }
                    _ => text(
                        &call(
                            "task.create",
                            json!({"workspace":self.view["task"]["workspace"]}),
                        )
                        .await?,
                        "id",
                    )
                    .to_owned(),
                };
                self.view = call("task.snapshot", json!({"taskId":next})).await?;
                self.id = next;
                self.files.clear();
                String::new()
            }
            "/attach" | "/paste" => {
                let f = if cmd == "/paste" {
                    clipboard(id).await?
                } else {
                    attach_file(id, Path::new(arg.trim())).await?
                };
                self.files.push(f);
                String::new()
            }
            "/images" => {
                if arg == "clear" {
                    self.files.clear()
                }
                String::new()
            }
            "/stop" => {
                call("task.stop", target).await?;
                "Stopped".into()
            }
            "/name" => {
                call("task.rename", json!({"taskId":id,"title":arg})).await?;
                String::new()
            }
            "/memory" | "/activity" => {
                let v = call("assistant.overview", json!({})).await?;
                if cmd == "/memory" {
                    rows(&v["memories"])
                        .map(|x| text(x, "text"))
                        .collect::<Vec<_>>()
                        .join("\n")
                } else {
                    list(&v["runs"])
                }
            }
            "/skills" => rows(&call("skill.list", target).await?)
                .map(|v| text(v, "name"))
                .collect::<Vec<_>>()
                .join("\n"),
            "/processes" => rows(&call("background.list", target).await?)
                .filter(|v| v["taskId"] == *id)
                .map(|v| format!("{}  {}", v["id"], v["state"]))
                .collect::<Vec<_>>()
                .join("\n"),
            "/providers" => rows(&call("configuration", json!({})).await?["providers"])
                .map(|v| format!("{}  {}", text(v, "id"), text(v, "name")))
                .collect::<Vec<_>>()
                .join("\n"),
            "/model" | "/connect" => {
                let (p, m) = arg.split_once(' ').context("Specify provider and model")?;
                let pid = if cmd == "/connect" {
                    configure(p, m).await?["providerId"].clone()
                } else {
                    json!(p)
                };
                call(
                    "model.select",
                    json!({"taskId":id,"providerId":pid,"model":m}),
                )
                .await?;
                String::new()
            }
            _ => {
                let (msg, mode) = match cmd {
                    "/queue" => (arg, "followUp"),
                    "/interrupt" => (arg, "interrupt"),
                    "/steer" => (arg, "steer"),
                    "/continue" => ("Continue", "steer"),
                    _ => (line, "steer"),
                };
                let ids = self.files.iter().map(|f| &f["id"]).collect::<Vec<_>>();
                call(
                    "task.input",
                    json!({"taskId":id,"text":msg,"attachments":ids,"mode":mode}),
                )
                .await?;
                self.files.clear();
                String::new()
            }
        };
        self.scroll = 0;
        Ok(())
    }
    fn draw(&mut self, input: &[char], pos: usize) -> Result<()> {
        let (w, h) = term::size()?;
        if w < 8 || h < 5 {
            return Ok(());
        }
        let width = (w - 1) as usize;
        let mut lines = vec![String::new()];
        for t in rows(&self.view["turns"]) {
            lines.push(if t["role"] == "user" {
                "You".into()
            } else {
                "Shun".into()
            });
            for tool in rows(&t["tools"]) {
                lines.push(format!(
                    "  {} · {}",
                    text(tool, "name"),
                    text(tool, "state")
                ))
            }
            lines.extend(wrap(text(t, "content"), width));
            lines.push(String::new())
        }
        lines.extend(wrap(&self.notice, width));
        let prefix = format!("› {}", input[..pos].iter().collect::<String>());
        let before = wrap(&prefix, width);
        let editor = wrap(&format!("› {}", input.iter().collect::<String>()), width);
        let start = before.len().saturating_sub((h as usize / 3).max(1));
        let visible = &editor[start..editor.len().min(start + h as usize / 3)];
        let n = h as usize - visible.len() - 2;
        self.scroll = self.scroll.min(lines.len().saturating_sub(n));
        let end = lines.len() - self.scroll;
        let title = format!(
            " Shun   {}   {}",
            text(&self.view["task"], "model"),
            text(&self.view["task"], "title")
        );
        let status = format!(
            " {}   /help   {}",
            if self.view["activeRun"].is_string() {
                "Working · Ctrl+C stop"
            } else {
                "Ready"
            },
            self.files
                .iter()
                .map(|f| text(f, "name"))
                .collect::<Vec<_>>()
                .join("  ")
        );
        let mut out = format!("\x1b[H\x1b[2J\x1b[1;36m{}\x1b[0m", &wrap(&title, width)[0]);
        for line in &lines[end.saturating_sub(n)..end] {
            out.push_str("\r\n");
            out.push_str(&wrap(line, width)[0])
        }
        out.push_str(&format!(
            "\x1b[{};1H\x1b[2m{}\x1b[0m\r\n{}",
            n + 2,
            &wrap(&status, width)[0],
            visible.join("\r\n")
        ));
        let x = unicode_width::UnicodeWidthStr::width(before.last().unwrap().as_str());
        print!("{out}\x1b[{};{}H", n + 2 + before.len() - start, x + 1);
        io::stdout().flush()?;
        Ok(())
    }
}
fn wrap(s: &str, w: usize) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut col = 0;
    for c in clean(s).chars() {
        let size = c.width().unwrap_or(0);
        if c == '\n' || col + size > w {
            out.push(String::new());
            col = 0
        }
        if c != '\n' {
            out.last_mut().unwrap().push(c);
            col += size
        }
    }
    out
}
async fn screen(id: String) -> Result<()> {
    let view = call("task.snapshot", json!({"taskId":id})).await?;
    let mut ui = Ui {
        id,
        view,
        files: vec![],
        notice: String::new(),
        scroll: 0,
    };
    term::enable_raw_mode()?;
    let _guard = Restore;
    execute!(
        io::stdout(),
        term::EnterAlternateScreen,
        event::EnableBracketedPaste
    )?;
    let mut input = Vec::<char>::new();
    let mut pos = 0;
    let mut dirty = true;
    let mut refresh = false;
    let mut last = std::time::Instant::now();
    loop {
        if refresh
            || last.elapsed().as_millis()
                >= if ui.view["activeRun"].is_string() {
                    120
                } else {
                    1800
                }
        {
            let diff = call(
                "task.events",
                json!({"taskId":ui.id,"after":ui.view["sequence"]}),
            )
            .await?;
            if refresh
                || diff["sequence"] != ui.view["sequence"]
                || diff["activeRun"] != ui.view["activeRun"]
            {
                if let Some(turns) = ui.view["turns"].as_array_mut() {
                    for row in rows(&diff["events"]) {
                        project(turns, row)
                    }
                }
                for key in ["sequence", "task", "activeRun"] {
                    ui.view[key] = diff[key].clone()
                }
                dirty = true
            }
            last = std::time::Instant::now();
            refresh = false
        }
        if dirty {
            ui.draw(&input, pos)?;
            dirty = false
        }
        if !event::poll(Duration::from_millis(60))? {
            continue;
        }
        dirty = true;
        match event::read()? {
            Event::Paste(s) => {
                for c in clean(&s.replace("\r\n", "\n").replace('\r', "\n")).chars() {
                    input.insert(pos, c);
                    pos += 1
                }
            }
            Event::Key(k) if k.kind != KeyEventKind::Release => match k.code {
                K::Char('d') if k.modifiers.contains(M::CONTROL) => break,
                K::Char('c') if k.modifiers.contains(M::CONTROL) => {
                    if ui.view["activeRun"].is_string() {
                        ui.submit("/stop").await?;
                        refresh = true
                    } else if input.is_empty() {
                        break;
                    } else {
                        input.clear();
                        pos = 0
                    }
                }
                K::Enter if k.modifiers.is_empty() => {
                    let line = input.iter().collect::<String>();
                    if matches!(line.as_str(), "/quit" | "/exit") {
                        break;
                    }
                    match ui.submit(&line).await {
                        Ok(()) => {
                            input.clear();
                            pos = 0;
                            refresh = true
                        }
                        Err(e) => ui.notice = e.to_string(),
                    }
                }
                K::Enter => {
                    input.insert(pos, '\n');
                    pos += 1
                }
                K::Char(c) if !k.modifiers.contains(M::CONTROL) => {
                    input.insert(pos, c);
                    pos += 1
                }
                K::Backspace if pos > 0 => {
                    pos -= 1;
                    input.remove(pos);
                }
                K::Delete if pos < input.len() => {
                    input.remove(pos);
                }
                K::Left => pos = pos.saturating_sub(1),
                K::Right => pos = (pos + 1).min(input.len()),
                K::Home => pos = 0,
                K::End => pos = input.len(),
                K::Up => ui.scroll += 1,
                K::Down => ui.scroll = ui.scroll.saturating_sub(1),
                K::PageUp => ui.scroll += 10,
                K::PageDown => ui.scroll = ui.scroll.saturating_sub(10),
                _ => {}
            },
            _ => {}
        }
    }
    Ok(())
}
