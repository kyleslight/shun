use super::*;
use crossterm::{
    cursor,
    event::{self, Event, KeyCode as K, KeyEventKind, KeyModifiers as M},
    execute, terminal as term,
};
use std::io::{self, IsTerminal, Write};
mod actions;
mod commands;
mod editor;
mod ephemeral;
mod feed;
mod integration;
mod screen;
use commands::COMMANDS;
use editor::Editor;
use event::MouseEventKind as Mouse;
use feed::*;
use integration::*;
use screen::*;
use std::collections::HashSet;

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
    let mut args = args.into_iter().peekable();
    let mut picker = false;
    let mut explicit_ws = false;
    let mut ephemeral = false;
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
                    "shun [directory] [-c | -r [ID] | --session ID] [--no-workspace]\nshun tasks | connect URL MODEL | service status|stop\nshun run|send|status|watch|stop|continue [--task ID] [--json] [--wait] [--file PATH] [MESSAGE]\nshun run --ephemeral [--file IMAGE] MESSAGE (no tools or saved task)\nIn the terminal:\n{}\nCtrl+D detach · Ctrl+C stop or return home · Ctrl+O toggle details",
                    COMMANDS
                        .iter()
                        .map(|(k, d)| format!("{k:16} {d}"))
                        .collect::<Vec<_>>()
                        .join("\n")
                );
                return Ok(());
            }
            "--task" | "--session" => id = args.next().context("Task ID required")?,
            "-r" | "--resume" => {
                if args
                    .peek()
                    .is_some_and(|s| !s.starts_with('-') && !Path::new(s).is_dir())
                {
                    id = args.next().unwrap()
                } else {
                    picker = true
                }
            }
            "--workspace" | "-w" => {
                explicit_ws = true;
                workspace = PathBuf::from(args.next().context("Directory required")?)
            }
            "--no-workspace" => {
                explicit_ws = true;
                workspace = PathBuf::new()
            }
            "-c" | "--continue" => resume = true,
            "--json" => json_out = true,
            "--wait" => wait = true,
            "--ephemeral" => ephemeral = true,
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
        "desktop" => return open_desktop(&id),
        path => {
            ensure!(!explicit_ws, "Provide only one workspace");
            workspace = path.into()
        }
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
    if interactive && cmd.is_empty() && !explicit_ws {
        workspace = PathBuf::new()
    }
    ensure!(
        (resume as u8 + picker as u8 + (!id.is_empty()) as u8) <= 1,
        "Choose one session option"
    );
    if resume {
        let all = call("task.list", json!({})).await?;
        if let Some(t) = rows(&all).find(|t| t["workspace"] == json!(workspace)) {
            id = text(t, "id").into()
        }
    }
    if interactive {
        return screen(id, workspace, picker).await;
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
    if ephemeral {
        ensure!(cmd == "run" && id.is_empty() && !resume && !picker && !json_out,
            "Use shun run --ephemeral [--file IMAGE] MESSAGE");
        return ephemeral::run(&message, &files).await;
    }
    if id.is_empty() {
        id = text(
            &call("task.create", json!({"workspace":workspace})).await?,
            "id",
        )
        .into()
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
            event::DisableMouseCapture,
            term::LeaveAlternateScreen
        );
        let _ = term::disable_raw_mode();
    }
}
#[derive(Default)]
struct Ui {
    id: String,
    view: V,
    files: Vec<V>,
    preview: Vec<String>,
    notice: String,
    until: u64,
    git: String,
    drafts: HashMap<String, (Editor, Vec<V>)>,
    expanded: HashSet<String>,
    hits: HashMap<usize, String>,
    limit: usize,
    scroll: Option<usize>,
    top: usize,
    max_scroll: usize,
    feed_start: usize,
    feed_end: usize,
}
impl Ui {
    fn toast(&mut self, s: &str) {
        self.notice = s.to_owned();
        self.until = now() + 6000
    }
    fn inspect(&mut self, title: &str, content: &str) -> Result<()> {
        let mut top: usize = 0;
        loop {
            let (w, h) = term::size()?;
            let w = (w as usize).saturating_sub(2).max(6);
            let mut panel = vec![label(title, PINK, w)];
            let lines = body(
                if content.is_empty() {
                    "No entries."
                } else {
                    content
                },
                w,
                false,
            );
            let count = (h as usize).saturating_sub(9).max(1);
            top = top.min(lines.len().saturating_sub(count));
            panel.extend(lines.into_iter().skip(top).take(count));
            panel.push(label("↑/↓ scroll · Esc close", DIM, w));
            self.draw(&Editor::default(), Some(&panel), false, &[])?;
            if let Event::Key(k) = event::read()?
                && k.kind != KeyEventKind::Release
            {
                match k.code {
                    K::Up => top = top.saturating_sub(1),
                    K::Down => top += 1,
                    K::PageDown => top += count,
                    K::PageUp => top = top.saturating_sub(count),
                    _ => break,
                }
            }
        }
        Ok(())
    }
    async fn select(&mut self, next: String, e: &mut Editor) -> Result<()> {
        let view = call("task.snapshot", json!({"taskId":next})).await?;
        if !self.id.is_empty() {
            self.drafts.insert(
                self.id.clone(),
                (std::mem::take(e), std::mem::take(&mut self.files)),
            );
        }
        (*e, self.files) = self.drafts.remove(&next).unwrap_or_default();
        self.id = next;
        self.view = view;
        self.preview.clear();
        self.expanded.clear();
        self.limit = 24;
        self.scroll = None;
        self.until = 0;
        self.git.clear();
        Ok(())
    }
    fn scroll_by(&mut self, delta: isize) {
        let top = self.top.saturating_add_signed(delta).min(self.max_scroll);
        self.scroll = (top < self.max_scroll).then_some(top)
    }
    async fn refresh(&mut self) -> Result<bool> {
        let diff = call(
            "task.events",
            json!({"taskId":self.id,"after":self.view["sequence"]}),
        )
        .await?;
        if diff["sequence"] == self.view["sequence"]
            && diff["task"] == self.view["task"]
            && diff["activeRun"] == self.view["activeRun"]
        {
            return Ok(false);
        }
        if diff["sequence"].as_u64() < self.view["sequence"].as_u64() {
            self.view = call("task.snapshot", json!({"taskId":self.id})).await?;
            return Ok(true);
        }
        if let Some(turns) = self.view["turns"].as_array_mut() {
            for row in rows(&diff["events"]) {
                project(turns, row)
            }
        }
        for key in ["task", "sequence", "activeRun"] {
            self.view[key] = diff[key].clone()
        }
        Ok(true)
    }
    async fn interact(&mut self, e: &mut Editor) -> Result<()> {
        let mut last_interrupt = 0;
        let mut poll = 0;
        let mut dirty = true;
        let mut git_at = 0;
        let mut git_ws = String::new();
        let (send, recv) = std::sync::mpsc::channel();
        loop {
            let active = self.view["activeRun"].is_string();
            if now() >= poll {
                dirty |= match self.refresh().await {
                    Ok(changed) => changed || active,
                    Err(_) => {
                        self.toast("Disconnected. Shun will reconnect; your draft is preserved.");
                        true
                    }
                };
                poll = now() + if active { 100 } else { 250 };
            }
            if self.until != 0 && now() >= self.until {
                self.until = 0;
                dirty = true
            }
            let ws = text(&self.view["task"], "workspace");
            if git_ws != ws || now() >= git_at {
                git_ws = ws.to_owned();
                git_at = now() + 5000;
                let folder = git_ws.clone();
                let tx = send.clone();
                std::thread::spawn(move || {
                    let git = git_status(&folder);
                    let _ = tx.send((folder, git));
                });
            }
            if let Ok((folder, git)) = recv.try_recv()
                && folder == ws
                && self.git != git
            {
                self.git = git;
                dirty = true
            }
            if dirty {
                let items = suggestions(e, ws);
                if e.selection >= items.len() {
                    e.selection = 0
                }
                self.draw(e, None, false, &items)?;
                dirty = false;
            }
            if !event::poll(Duration::from_millis(50))? {
                continue;
            }
            dirty = true;
            match event::read()? {
                Event::Paste(s) => {
                    let path = pasted_path(&s);
                    if path.is_some() || s.is_empty() {
                        match self.attach(path.as_deref()).await {
                            Ok(()) => continue,
                            Err(err) => self.toast(&err.to_string()),
                        }
                    }
                    e.checkpoint();
                    e.insert(&s.replace("\r\n", "\n").replace('\r', "\n"));
                }
                Event::Mouse(m) => match m.kind {
                    Mouse::ScrollUp => self.scroll_by(-3),
                    Mouse::ScrollDown => self.scroll_by(3),
                    Mouse::Down(event::MouseButton::Left) => {
                        let r = m.row as usize;
                        if (self.feed_start..self.feed_end).contains(&r)
                            && let Some(id) = self.hits.get(&(r - self.feed_start + self.top))
                        {
                            if id.is_empty() {
                                self.limit += 24
                            } else if !self.expanded.remove(id) {
                                self.expanded.insert(id.clone());
                            }
                        }
                    }
                    _ => {}
                },
                Event::Key(k) if k.kind != KeyEventKind::Release => {
                    let ctrl = k.modifiers.contains(M::CONTROL);
                    let items = suggestions(e, text(&self.view["task"], "workspace"));
                    let n = items.len();
                    match k.code {
                        K::Char('d') if ctrl && e.value.is_empty() => break,
                        K::Char('c') if ctrl => {
                            if self.view["activeRun"].is_string() {
                                if let Err(err) = self.submit("/stop", e).await {
                                    self.toast(&err.to_string())
                                }
                                poll = 0
                            } else if rows(&self.view["turns"]).next().is_some() {
                                if let Err(err) = self.submit("/new", e).await {
                                    self.toast(&err.to_string())
                                }
                            } else if now().saturating_sub(last_interrupt) < 500 {
                                break;
                            } else {
                                last_interrupt = now();
                                e.reset();
                                self.toast("Press Ctrl+C again to exit.")
                            }
                        }
                        K::Char('o') if ctrl => {
                            let ids: HashSet<_> = rows(&self.view["turns"])
                                .filter(|t| rows(&t["tools"]).next().is_some())
                                .map(|t| text(t, "id").to_owned())
                                .collect();
                            if ids.is_subset(&self.expanded) {
                                self.expanded.clear()
                            } else {
                                self.expanded = ids
                            }
                        }
                        K::Char('v') if ctrl || k.modifiers.contains(M::SUPER) => {
                            if let Err(err) = self.attach(None).await {
                                self.toast(&err.to_string())
                            }
                        }
                        K::Esc => {
                            e.dismissed = true;
                            self.until = 0;
                            self.preview.clear()
                        }
                        K::Up if n > 0 => e.selection = (e.selection + n - 1) % n,
                        K::Down if n > 0 => e.selection = (e.selection + 1) % n,
                        K::Tab if n > 0 => {
                            let mut next = items[e.selection % n].0.clone();
                            if next.starts_with('/') && !next.contains(' ') {
                                next.push(' ')
                            }
                            e.set(next)
                        }
                        K::Enter if k.modifiers.is_empty() => {
                            if n > 0 && !e.value.contains(' ') && e.value.starts_with('/') {
                                e.set(items[e.selection % n].0.clone())
                            }
                            let line = e.value.clone();
                            if matches!(line.trim(), "/quit" | "/exit") {
                                break;
                            }
                            if line.starts_with('/') {
                                e.reset()
                            }
                            if let Err(err) = self.submit(&line, e).await {
                                self.toast(&err.to_string())
                            }
                            poll = 0
                        }
                        K::PageUp => self.scroll_by(-10),
                        K::PageDown => self.scroll_by(10),
                        _ => e.key(k),
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
}
async fn screen(id: String, workspace: PathBuf, picker: bool) -> Result<()> {
    ensure!(
        io::stdout().is_terminal(),
        "Interactive Shun needs a terminal"
    );
    term::enable_raw_mode()?;
    let guard = Restore;
    execute!(
        io::stdout(),
        term::EnterAlternateScreen,
        event::EnableBracketedPaste,
        event::EnableMouseCapture
    )?;
    let mut ui = Ui {
        view: json!({"task":{"workspace":workspace}}),
        ..Ui::default()
    };
    let mut editor = Editor::default();
    let setup = ui.setup().await;
    let next = if picker {
        match ui.session(true).await {
            Ok(id) => id,
            Err(err) if err.to_string() == "Cancelled." => return Ok(()),
            Err(err) => return Err(err),
        }
    } else if id.is_empty() {
        ui.create("").await?
    } else {
        id
    };
    ui.select(next, &mut editor).await?;
    if let Err(err) = setup {
        ui.toast(&format!(
            "{err} Use /providers, /model, or /new to continue."
        ))
    }
    ui.interact(&mut editor).await?;
    drop(guard);
    if rows(&ui.view["turns"]).next().is_some() {
        if ui.view["activeRun"].is_string() {
            println!("Task continues running in Shun.")
        }
        println!(
            "Resume this conversation:\n  shun --session {}",
            clean(&ui.id)
        )
    }
    Ok(())
}
