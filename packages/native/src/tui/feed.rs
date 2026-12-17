use super::*;
use pulldown_cmark::{CodeBlockKind, Event as Md, Options, Parser, Tag, TagEnd};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;
pub(super) const PINK: &str = "\x1b[38;5;205m";
pub(super) const DIM: &str = "\x1b[2m";
pub(super) const RESET: &str = "\x1b[0m";
pub(super) fn clip(s: &str, w: usize) -> String {
    let s = clean(s).replace('\n', " ");
    if s.width() <= w {
        return s;
    }
    let mut left = w.saturating_sub(1);
    let mut out = String::new();
    for g in s.graphemes(true) {
        if g.width() > left {
            break;
        }
        left -= g.width();
        out.push_str(g)
    }
    out.push('…');
    out
}
pub(super) fn label(s: &str, style: &str, w: usize) -> String {
    format!(" {style}{}{RESET}", clip(s, w))
}
struct Body {
    lines: Vec<String>,
    col: usize,
    width: usize,
    style: Vec<&'static str>,
}
impl Body {
    fn line(&mut self) {
        self.lines.push(" ".into());
        self.col = 0
    }
    fn end(&mut self) {
        if self.col > 0 {
            self.line()
        }
    }
    fn write(&mut self, s: &str, style: &str) {
        let color = self.style.concat() + style;
        let mut span = String::new();
        for word in s.split_word_bounds() {
            if self.col > 0 && word.width() <= self.width && word.width() + self.col > self.width {
                self.flush(&mut span, &color);
                self.line();
                if word == " " {
                    continue;
                }
            }
            for g in word.graphemes(true) {
                if g == "\n" || self.col + g.width() > self.width {
                    self.flush(&mut span, &color);
                    self.line()
                }
                if g != "\n" {
                    span.push_str(g);
                    self.col += g.width()
                }
            }
        }
        self.flush(&mut span, &color)
    }
    fn flush(&mut self, s: &mut String, color: &str) {
        if !s.is_empty() {
            let line = self.lines.last_mut().unwrap();
            line.push_str(color);
            line.push_str(s);
            if !color.is_empty() {
                line.push_str(RESET)
            }
            s.clear()
        }
    }
}
pub(super) fn body(s: &str, w: usize, markdown: bool) -> Vec<String> {
    let mut b = Body {
        lines: vec![" ".into()],
        col: 0,
        width: w,
        style: vec![],
    };
    let s = clean(s);
    if !markdown {
        b.write(&s, "");
        return b.lines;
    }
    let mut lists = vec![];
    let mut link = String::new();
    for e in Parser::new_ext(
        &s,
        Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TABLES | Options::ENABLE_TASKLISTS,
    ) {
        match e {
            Md::Start(t) => match t {
                Tag::Heading { .. } => b.style.push("\x1b[1;38;5;205m"),
                Tag::Strong => b.style.push("\x1b[1m"),
                Tag::Emphasis => b.style.push("\x1b[3m"),
                Tag::Strikethrough => b.style.push("\x1b[9m"),
                Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. } => {
                    link = dest_url.to_string();
                    b.style.push(PINK)
                }
                Tag::List(start) => {
                    b.end();
                    lists.push(start)
                }
                Tag::Item => {
                    b.end();
                    b.write(&"  ".repeat(lists.len().saturating_sub(1)), "");
                    if let Some(Some(i)) = lists.last_mut() {
                        b.write(&format!("{i}. "), PINK);
                        *i += 1
                    } else {
                        b.write("• ", PINK)
                    }
                }
                Tag::BlockQuote(_) => {
                    b.write("│ ", DIM);
                    b.style.push(DIM)
                }
                Tag::CodeBlock(kind) => {
                    b.end();
                    b.write("─", DIM);
                    if let CodeBlockKind::Fenced(lang) = kind {
                        b.write(&format!(" {lang}"), DIM)
                    }
                    b.line()
                }
                Tag::TableHead => b.style.push("\x1b[1m"),
                _ => {}
            },
            Md::End(t) => match t {
                TagEnd::Heading(_) | TagEnd::BlockQuote(_) | TagEnd::TableHead => {
                    b.style.pop();
                    b.end()
                }
                TagEnd::Strong | TagEnd::Emphasis | TagEnd::Strikethrough => {
                    b.style.pop();
                }
                TagEnd::Link | TagEnd::Image => {
                    b.style.pop();
                    b.write(&format!(" ({link})"), DIM)
                }
                TagEnd::Paragraph => {
                    b.end();
                    if lists.is_empty() {
                        b.line()
                    }
                }
                TagEnd::CodeBlock => {
                    b.end();
                    b.write("─", DIM);
                    b.line()
                }
                TagEnd::List(_) => {
                    lists.pop();
                    b.end()
                }
                TagEnd::TableCell => b.write(" │ ", DIM),
                TagEnd::TableRow | TagEnd::Item => b.end(),
                _ => {}
            },
            Md::Text(s) | Md::Html(s) | Md::InlineHtml(s) => b.write(&s, ""),
            Md::Code(s) => b.write(&s, PINK),
            Md::SoftBreak | Md::HardBreak => b.line(),
            Md::TaskListMarker(done) => b.write(if done { "☑ " } else { "☐ " }, PINK),
            Md::Rule => {
                b.write(&"─".repeat(w), DIM);
                b.line()
            }
            _ => {}
        }
    }
    while b.lines.last().is_some_and(|s| s.trim().is_empty()) {
        b.lines.pop();
    }
    b.lines
}
fn tool(t: &V) -> (String, String) {
    let input = &t["input"];
    let name = text(t, "name");
    let running = t["state"] == "running";
    let failed = t["state"] == "error";
    let (action, target) = match name {
        "bash" | "run" | "shell" => (
            if running {
                "Running command"
            } else if failed {
                "Command failed"
            } else {
                "Command completed"
            },
            text(input, "command"),
        ),
        "read" | "read_file" => ("Read", text(input, "path")),
        "write" | "edit" | "write_file" => ("Changed", text(input, "path")),
        "web_search" => (
            if running {
                "Searching web"
            } else if failed {
                "Web search failed"
            } else {
                "Searched web"
            },
            text(input, "query"),
        ),
        "web_read" => ("Read web page", text(input, "url")),
        _ => (
            name,
            ["path", "file_path", "query", "url", "command"]
                .iter()
                .map(|k| text(input, k))
                .find(|v| !v.is_empty())
                .unwrap_or(""),
        ),
    };
    (action.into(), format!("{action} {target}"))
}
impl Ui {
    pub(super) fn feed(&mut self, w: usize) -> Vec<String> {
        let turns = self.view["turns"].as_array().map_or(&[][..], Vec::as_slice);
        let mut out = vec![];
        self.hits.clear();
        let hidden = turns.len().saturating_sub(self.limit);
        if hidden > 0 {
            self.hits.insert(0, String::new());
            out.push(label(
                &format!(
                    "▸ Show {} earlier messages · {hidden} hidden",
                    hidden.min(24)
                ),
                DIM,
                w,
            ))
        }
        for (i, t) in turns.iter().enumerate().skip(hidden) {
            let user = t["role"] == "user";
            if i > hidden && user {
                out.push(String::new())
            }
            out.push(label(if user { "You" } else { "Shun" }, PINK, w));
            let id = text(t, "id");
            if rows(&t["tools"]).next().is_some() {
                let expanded = self.expanded.contains(id);
                let mut titles = vec![];
                for item in rows(&t["tools"]) {
                    let title = tool(item).0;
                    if !titles.contains(&title) {
                        titles.push(title)
                    }
                }
                let extra = titles.len().saturating_sub(2);
                let more = if extra > 0 {
                    format!(" · +{extra} more")
                } else {
                    String::new()
                };
                self.hits.insert(out.len(), id.into());
                out.push(label(
                    &format!(
                        "{} {}{more}",
                        if expanded { "▾" } else { "▸" },
                        titles[extra..].join(" · ")
                    ),
                    DIM,
                    w,
                ));
                for item in rows(&t["tools"]) {
                    let state = text(item, "state");
                    if expanded || matches!(state, "running" | "error") {
                        let prefix = match state {
                            "running" => "◌ ",
                            "error" => "✗ ",
                            _ => "",
                        };
                        out.push(label(
                            &format!("  {prefix}{} · {state}", tool(item).1),
                            DIM,
                            w,
                        ));
                        let output = text(item, "output");
                        if expanded && !output.is_empty() {
                            out.extend(
                                body(output, w, false)
                                    .into_iter()
                                    .map(|l| format!("{DIM}{l}{RESET}")),
                            )
                        } else if state == "error" {
                            out.push(label(output.lines().next().unwrap_or_default(), DIM, w))
                        }
                    }
                }
                if expanded {
                    self.hits.insert(out.len(), id.into());
                    out.push(label("▾ Hide details", DIM, w))
                }
            }
            if !text(t, "content").is_empty() {
                out.extend(body(text(t, "content"), w, !user))
            }
            for file in rows(&t["attachments"]) {
                out.push(label(&format!("[{}]", text(file, "name")), DIM, w))
            }
            if !user && self.view["activeRun"].as_str() == Some(id) {
                let spinner =
                    ['⠋', '⠙', '⠹', '⠸', '⠼', '⠴', '⠦', '⠧', '⠇', '⠏'][(now() / 100 % 10) as usize];
                let phase = if rows(&t["tools"]).any(|t| t["state"] == "running") {
                    "Working"
                } else {
                    "Thinking"
                };
                out.push(label(&format!("{spinner} {phase}"), DIM, w))
            }
        }
        out
    }
}
