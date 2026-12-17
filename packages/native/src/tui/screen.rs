use super::*;
use unicode_width::UnicodeWidthStr;
pub(super) type Choice = (String, String, String);
pub(super) fn item(value: &str, label: &str, desc: &str) -> Choice {
    (value.into(), label.into(), desc.into())
}
pub(super) fn options(names: &[&str]) -> Vec<Choice> {
    names.iter().map(|s| item(s, s, "")).collect()
}
pub(super) fn commands() -> Vec<Choice> {
    COMMANDS
        .iter()
        .map(|(name, desc)| item(name, name, desc))
        .collect()
}
fn choices(items: &[Choice], index: usize, w: usize, count: usize, menu: bool) -> Vec<String> {
    if items.is_empty() {
        return vec![label("No matches", DIM, w)];
    }
    let start = index
        .saturating_sub(count / 2)
        .min(items.len().saturating_sub(count));
    let pad = if menu { "" } else { " " };
    let names = items
        .iter()
        .map(|x| x.1.width())
        .max()
        .unwrap_or(0)
        .min(w / 2);
    let names = if menu {
        30.min(w / 2)
    } else {
        (names + 1).min(w / 2)
    };
    let mut result: Vec<_> = items
        .iter()
        .enumerate()
        .skip(start)
        .take(count)
        .map(|(i, (_, name, desc))| {
            let title = if desc.is_empty() || w < 32 {
                clip(name, w.saturating_sub(2))
            } else {
                clip(name, names)
            };
            let detail = if desc.is_empty() || w < 32 {
                String::new()
            } else {
                format!(
                    "{}{}",
                    " ".repeat(names.saturating_sub(title.width()) + 2),
                    clip(desc, w.saturating_sub(names + 4))
                )
            };
            format!(
                "{pad}{}{}{title}{RESET}{DIM}{detail}{RESET}",
                if i == index { PINK } else { "" },
                if i == index { "→ " } else { "  " }
            )
        })
        .collect();
    if items.len() > count {
        result.push(format!(
            "{pad}  {DIM}({}/{}){RESET}",
            index + 1,
            items.len()
        ));
    }
    result
}
pub(super) fn suggestions(e: &Editor, workspace: &str) -> Vec<Choice> {
    if e.dismissed || e.cursor != e.value.len() {
        return vec![];
    }
    if e.value.starts_with('/') && !e.value.contains(char::is_whitespace) {
        return commands()
            .into_iter()
            .filter(|c| c.0.starts_with(&e.value))
            .map(|(key, name, desc)| (key, name[1..].to_owned(), desc))
            .collect();
    }
    let start = if e.value.starts_with("/attach ") {
        8
    } else if e.value.starts_with("/new ") {
        5
    } else if let Some(n) = e
        .value
        .rfind('@')
        .filter(|&i| i == 0 || e.value[..i].ends_with(char::is_whitespace))
    {
        n + 1
    } else {
        return vec![];
    };
    let path = &e.value[start..];
    let (dir, prefix) = path.split_at(path.rfind(['/', '\\']).map_or(0, |i| i + 1));
    let base = if workspace.is_empty() {
        Path::new(".")
    } else {
        Path::new(workspace)
    };
    let mut items = vec![];
    for entry in fs::read_dir(base.join(dir)).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.starts_with(prefix)
            || name.starts_with('.') && !prefix.starts_with('.')
            || name.chars().any(char::is_control)
        {
            continue;
        }
        let folder = entry.path().is_dir();
        if e.value.starts_with("/new ") && !folder {
            continue;
        }
        let suffix = if folder { "/" } else { "" };
        let name = format!("{name}{suffix}");
        items.push(item(
            &format!("{}{dir}{name}", &e.value[..start]),
            &name,
            "",
        ));
        if items.len() >= 200 {
            break;
        }
    }
    items.sort();
    items
}
fn tokens(v: u64) -> String {
    if v >= 1000 {
        format!("{}k", (v as f64 / 100.).round() / 10.)
    } else {
        v.to_string()
    }
}
fn status(view: &V, git: &str) -> String {
    let t = &view["task"];
    let ws = text(t, "workspace");
    let model = text(t, "model");
    let mut parts = vec![];
    if let Some(name) = Path::new(ws).file_name() {
        parts.push(name.to_string_lossy().into_owned())
    }
    if !git.is_empty() {
        parts.push(git.into())
    }
    parts.push(if model.is_empty() { "No model" } else { model }.to_owned());
    if let Some(c) = rows(&view["turns"])
        .rev()
        .map(|t| &t["contextUsage"])
        .find(|v| v.is_object())
    {
        let used = c["usedTokens"]
            .as_u64()
            .or_else(|| c["usedCharacters"].as_u64().map(|n| (n * 2).div_ceil(5)));
        let limit = t["contextWindow"]
            .as_u64()
            .filter(|_| !view["activeRun"].is_string())
            .or_else(|| c["budgetTokens"].as_u64())
            .or_else(|| c["budgetCharacters"].as_u64().map(|n| n * 2 / 5));
        if let (Some(u), Some(b)) = (used, limit.filter(|b| *b > 0)) {
            parts.push(format!(
                "{}{} / {} · {:.0}%",
                if c["exactTokens"] == true { "" } else { "~" },
                tokens(u),
                tokens(b),
                u as f64 * 100. / b as f64
            ))
        }
    }
    parts.join(" · ")
}
fn header(view: &V, w: usize, modal: bool) -> Vec<String> {
    let task = &view["task"];
    let title = text(task, "title");
    let version = env!("SHUN_BUNDLE_VERSION");
    let mut lines = vec![String::new()];
    if modal || rows(&view["turns"]).next().is_some() || w < 32 {
        let running = if view["activeRun"].is_string() {
            "  • Running"
        } else {
            ""
        };
        let title = if title.is_empty() {
            format!("v{version}")
        } else {
            title.to_owned()
        };
        lines.push(format!(
            " {PINK}\x1b[1m{}{RESET}{DIM}{}{RESET}",
            clip("SHUN", w),
            if w >= 7 {
                clip(&format!("  {title}{running}"), w - 4)
            } else {
                String::new()
            }
        ))
    } else {
        if w >= 52 {
            for s in [
                r"   _____ __  ____  ___   __",
                r"  / ___// / / / / / / | / /",
                r"  \__ \/ /_/ / / / /  |/ /",
                r" ___/ / __  / /_/ / /|  /",
            ] {
                lines.push(label(s, PINK, w))
            }
            lines.push(format!(
                r" {PINK}/____/_/ /_/\____/_/ |_/{RESET}    {DIM}v{version}{RESET}"
            ));
            lines.push(String::new());
            lines.push(label(
                "Serious coding agents, running on hardware you own.",
                DIM,
                w,
            ));
            lines.push(String::new());
            lines.push(label(
                if title.is_empty() {
                    "Welcome to Shun"
                } else {
                    title
                },
                "",
                w,
            ));
            lines.push(String::new());
            for (k, name, fallback) in [
                ("model", "MODEL      ", "Choose a model to get started"),
                ("workspace", "PROJECT    ", "No project selected"),
            ] {
                let v = text(task, k);
                lines.push(format!(
                    " {DIM}{name}{RESET}{}",
                    clip(if v.is_empty() { fallback } else { v }, w - 11)
                ))
            }
            lines.push(String::new())
        } else {
            lines.push(label("SHUN", "\x1b[1;38;5;205m", w))
        }
        lines.push(label("/new to start · /resume for history", DIM, w));
        lines.push(label("Also available on Desktop:", DIM, w));
        lines.push(label("https://shunagent.com/download", "", w));
    }
    lines.push(String::new());
    lines
}
impl Ui {
    pub(super) fn frame(
        &mut self,
        e: &Editor,
        cols: usize,
        h: usize,
        panel: Option<&[String]>,
        secret: bool,
        items: &[Choice],
    ) -> String {
        if h < 5 || cols < 8 {
            return "\x1b[H\x1b[J".into();
        }
        let w = cols - 2;
        let (edit, y, x) = e.layout(w, (h / 3).max(1), secret);
        let mut bottom = vec![];
        for f in &self.files {
            bottom.push(label(&format!("[{}]", text(f, "name")), DIM, w))
        }
        bottom.extend(
            self.preview
                .iter()
                .filter(|l| l.matches('▀').count() <= w)
                .cloned(),
        );
        if let Some(lines) = panel {
            bottom.extend_from_slice(lines)
        }
        let mut below = if items.is_empty() {
            vec![]
        } else {
            choices(
                items,
                e.selection,
                w,
                7.min(h.saturating_sub(edit.len() + 6)),
                false,
            )
        };
        below.truncate(h.saturating_sub(edit.len() + 4));
        let reserved = edit.len() + 3 + below.len();
        let skip = bottom.len().saturating_sub(h.saturating_sub(reserved + 1));
        bottom.drain(..skip);
        let available = h.saturating_sub(reserved + bottom.len());
        let mut lines = header(&self.view, w, panel.is_some());
        lines.drain(..lines.len().saturating_sub(available));
        self.feed_start = lines.len();
        let feed = self.feed(w);
        let room = available - lines.len();
        self.max_scroll = feed.len().saturating_sub(room);
        self.top = self.scroll.unwrap_or(self.max_scroll).min(self.max_scroll);
        self.feed_end = self.feed_start + room.min(feed.len());
        lines.extend(feed.into_iter().skip(self.top).take(room));
        lines.extend(bottom);
        let border = format!("{PINK}{}{RESET}", "─".repeat(cols));
        if !secret {
            lines.push(border.clone())
        }
        let row = lines.len() + y + 1;
        lines.extend(edit.iter().map(|l| format!(" {l}")));
        if !secret {
            lines.push(border)
        }
        lines.append(&mut below);
        lines.push(if self.until > now() {
            label(&self.notice, "", w)
        } else {
            label(&status(&self.view, &self.git), DIM, w)
        });
        let mut out = String::from("\x1b[?25l\x1b[H");
        for (i, l) in lines.iter().enumerate() {
            out.push_str(&format!("\x1b[{};1H\x1b[2K{l}{RESET}", i + 1))
        }
        if lines.len() < h {
            out.push_str(&format!("\x1b[{};1H\x1b[J", lines.len() + 1))
        }
        out.push_str(&format!("\x1b[{row};{}H\x1b[?25h", x + 2));
        out
    }
    pub(super) fn draw(
        &mut self,
        e: &Editor,
        panel: Option<&[String]>,
        secret: bool,
        items: &[Choice],
    ) -> Result<()> {
        let (w, h) = term::size()?;
        let s = self.frame(e, w as usize, h as usize, panel, secret, items);
        let mut out = io::stdout().lock();
        out.write_all(s.as_bytes())?;
        out.flush()?;
        Ok(())
    }
    pub(super) fn choose(&mut self, title: &str, items: Vec<Choice>) -> Result<String> {
        ensure!(!items.is_empty(), "No items available.");
        let mut e = Editor::default();
        let mut i = 0;
        loop {
            let (cols, h) = term::size()?;
            let w = (cols as usize).saturating_sub(2).max(6);
            let q = e.value.to_lowercase();
            let matched: Vec<_> = items
                .iter()
                .filter(|v| v.1.to_lowercase().contains(&q) || v.2.to_lowercase().contains(&q))
                .cloned()
                .collect();
            let mut lines = vec![
                String::new(),
                label(title, "", w),
                String::new(),
                format!("> {}", clip(&e.value, w.saturating_sub(1))),
            ];
            lines.extend(choices(
                &matched,
                i,
                w,
                10.min((h as usize).saturating_sub(13).max(1)),
                true,
            ));
            lines.push(label(
                "Type to search · ↑/↓ choose · Enter confirm · Esc / Ctrl+C cancel",
                DIM,
                w,
            ));
            self.draw(&Editor::default(), Some(&lines), false, &[])?;
            let row = self.feed_end + self.files.len() + self.preview.len() + 3;
            execute!(
                io::stdout(),
                cursor::MoveTo(
                    (2 + e.value[..e.cursor].width()).min(w) as u16,
                    row.min(h.saturating_sub(1) as usize) as u16
                )
            )?;
            let n = matched.len().max(1);
            match event::read()? {
                Event::Paste(s) => {
                    e.insert(&s);
                    i = 0
                }
                Event::Key(k) if k.kind != KeyEventKind::Release => match k.code {
                    K::Esc => bail!("Cancelled."),
                    K::Char('c' | 'd') if k.modifiers.contains(M::CONTROL) => bail!("Cancelled."),
                    K::Up => i = (i + n - 1) % n,
                    K::Down => i = (i + 1) % n,
                    K::Enter => {
                        if let Some(c) = matched.get(i) {
                            return Ok(c.0.clone());
                        }
                    }
                    _ => {
                        e.key(k);
                        i = 0
                    }
                },
                _ => {}
            }
        }
    }
    pub(super) fn ask(&mut self, title: &str, initial: &str, secret: bool) -> Result<String> {
        let mut e = Editor::default();
        e.set(initial.into());
        loop {
            let w = (term::size()?.0 as usize).saturating_sub(2).max(6);
            let mut lines = body(title, w, false);
            lines.push(String::new());
            self.draw(&e, Some(&lines), secret, &[])?;
            match event::read()? {
                Event::Paste(s) => e.insert(s.trim_end()),
                Event::Key(k) if k.kind != KeyEventKind::Release => match k.code {
                    K::Esc => bail!("Cancelled."),
                    K::Char('c' | 'd') if k.modifiers.contains(M::CONTROL) => bail!("Cancelled."),
                    K::Enter => return Ok(e.value),
                    _ => e.key(k),
                },
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> Ui {
        Ui {
            view: json!({"task":{"model":"fixture","title":"New task","workspace":""},"turns":[]}),
            limit: 24,
            ..Ui::default()
        }
    }
    #[test]
    fn welcome_and_command_palette_keep_the_editor_on_the_original_rows() {
        let mut ui = fixture();
        let mut e = Editor::default();
        let home = ui.frame(&e, 80, 26, None, false, &[]);
        assert!(home.contains("\x1b[20;2H"));
        assert!(home.contains("No project selected"));
        assert!(!home.contains("/trust"));
        e.set("/".into());
        let slash = ui.frame(&e, 80, 26, None, false, &suggestions(&e, ""));
        assert!(slash.contains("\x1b[16;3H"));
        assert!(slash.contains("(1/26)"));
        assert!(slash.contains("Open your Shun assistant"));
        assert!(!slash.contains("Resume a conversation"));
        assert!(header(&ui.view, 30, false).join("").contains("SHUN"));
        assert!(!header(&ui.view, 30, false).join("").contains("https://"));
    }
    #[test]
    fn context_and_project_status() {
        let v = json!({"task":{"workspace":"/tmp/demo","model":"local"},"turns":[{"contextUsage":{"usedTokens":1250,"budgetTokens":5000,"exactTokens":true}}]});
        assert_eq!(
            status(&v, "main*"),
            "demo · main* · local · 1.3k / 5k · 25%"
        );
    }
    #[test]
    fn scroll_and_details_survive_new_output() {
        let mut ui = fixture();
        ui.view["turns"] = json!([{"id":"x","role":"assistant","tools":[{"state":"done","name":"bash","input":{"command":"echo ok"},"output":"secret-detail"}],"content":"top\n1\n2\n3\n4\n5\n6\n7\n8\n9"}]);
        let e = Editor::default();
        let frame = ui.frame(&e, 40, 12, None, false, &[]);
        assert!(!frame.contains("secret-detail"));
        ui.scroll_by(-50);
        ui.expanded.insert("x".into());
        let frame = ui.frame(&e, 40, 12, None, false, &[]);
        assert!(frame.contains("secret-detail"));
        ui.view["turns"][0]["content"] = json!("top\n1\n2\n3\n4\n5\n6\n7\n8\n9\nten");
        assert!(
            ui.frame(&e, 40, 12, None, false, &[])
                .contains("secret-detail")
        );
    }
}
