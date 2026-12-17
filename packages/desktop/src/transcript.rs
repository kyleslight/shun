use super::*;

use std::time::Duration;

fn research_counts(tools: &[Value]) -> (usize, usize, bool) {
    let (mut settled, mut total, mut live) = (0, 0, false);
    for tool in tools {
        if let Some(lines) = tool["lines"].as_array() {
            total += lines.len();
            for line in lines {
                if matches!(line["state"].as_str(), Some("done" | "failed")) {
                    settled += 1;
                } else if tool["state"] == "running" {
                    live = true;
                }
            }
        }
    }
    (settled, total, live)
}

#[::core::prelude::v1::test]
fn research_progress_counts_lines_across_batches() {
    let mut tools = [
        json!({"state":"done","lines":[{"state":"failed"},{"state":"done"}]}),
        json!({"state":"running","lines":[{"state":"running"},{"state":"pending"}]}),
        json!({"state":"running"}),
    ];
    assert_eq!(research_counts(&tools), (2, 4, true));
    tools[1]["state"] = json!("cancelled");
    assert_eq!(research_counts(&tools), (2, 4, false));
}

#[derive(Default)]
pub(super) struct Feedback {
    next: usize,
    pub copies: Vec<usize>,
    pub codes: HashMap<(usize, usize), usize>,
}

// Reserve one gutter per list so the text column stays fixed across 9 → 10.
fn list_indent(items: &[Value], user: bool) -> f32 {
    let digits = items
        .iter()
        .filter_map(|item| item["label"].as_str()?.strip_suffix('.'))
        .map(str::len)
        .max()
        .unwrap_or(1);
    let base = if user { 21.42 } else { 20. };
    base + 9. * digits.saturating_sub(1) as f32
}

impl Desktop {
    fn copy_content(&mut self, text: String, code: Option<(usize, usize)>, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.feedback.next = self.feedback.next.wrapping_add(1);
        let id = self.feedback.next;
        let delay = if let Some(key) = code {
            self.feedback.codes.insert(key, id);
            1200
        } else {
            if self.feedback.copies.len() == 3 {
                self.feedback.copies.remove(0);
            }
            self.feedback.copies.push(id);
            3800
        };
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(delay))
                .await;
            let _ = this.update(cx, |s, cx| {
                if let Some(key) = code {
                    if s.feedback.codes.get(&key) != Some(&id) {
                        return;
                    }
                    s.feedback.codes.remove(&key);
                } else {
                    s.feedback.copies.retain(|item| *item != id);
                }
                cx.notify()
            });
        })
        .detach()
    }
    pub fn copy_toasts(&self) -> Div {
        let mut viewport = div()
            .absolute()
            .top(px(60.))
            .left(px(if self.sidebar { self.ui.width } else { 0. }))
            .right(px(0.))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(6.));
        for &id in &self.feedback.copies {
            viewport = viewport.child(
                div()
                    .flex()
                    .relative()
                    .h(px(38.))
                    .px(px(14.))
                    .rounded(px(11.))
                    .shadow_lg()
                    .gap(px(8.))
                    .items_center()
                    .bg(crate::theme::color(0xefefef))
                    .text_color(crate::theme::color(0x161616))
                    .text_size(px(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(icon!("check", 14.).text_color(crate::theme::color(0x161616)))
                    .child(theme::tr("Copied", "已复制"))
                    .with_animation(
                        ("copy-toast", id),
                        Animation::new(Duration::from_millis(200)),
                        |d, t| {
                            let ease = motion::ease(t);
                            d.opacity(ease).top(px(-4. * (1. - ease)))
                        },
                    ),
            )
        }
        viewport
    }
}

type Position = (usize, usize, usize);

#[derive(Default)]
pub(super) struct Selection {
    start: Position,
    end: Position,
    dragging: bool,
}
impl Selection {
    pub fn finish(&mut self) {
        self.dragging = false;
    }
    fn selected_text(&self, turns: &[Value]) -> String {
        let (a, b) = (self.start.min(self.end), self.start.max(self.end));
        if a == b || b.0 >= turns.len() {
            return String::new();
        }
        let mut out = Vec::new();
        for (i, turn) in turns.iter().enumerate().take(b.0 + 1).skip(a.0) {
            let mut parts = vec![];
            if turn["blocks"].is_array() {
                collect_parts(&turn["blocks"], &mut parts)
            } else {
                let raw = field(turn, "content");
                parts.push(if raw.is_empty() {
                    field(turn, "phase")
                } else {
                    raw
                });
            }
            for (j, part) in parts.into_iter().enumerate() {
                if (i, j) < (a.0, a.1) || (i, j) > (b.0, b.1) {
                    continue;
                }
                let left = if (i, j) == (a.0, a.1) { a.2 } else { 0 };
                let right = if (i, j) == (b.0, b.1) {
                    b.2
                } else {
                    part.len()
                };
                if let Some(text) = part.get(left..right) {
                    out.push(text.to_owned())
                }
            }
        }
        out.join("\n")
    }
    pub fn copy(&self, turns: &[Value], cx: &mut App) {
        let text = self.selected_text(turns);
        if !text.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(text))
        }
    }
}

// Rebuild only on copy. Pointer events can skip whole blocks and virtualized rows.
fn collect_parts(blocks: &Value, out: &mut Vec<String>) {
    let spans = |v: &Value| {
        v.as_array()
            .into_iter()
            .flatten()
            .filter_map(|s| s["text"].as_str())
            .collect::<String>()
    };
    for b in blocks.as_array().into_iter().flatten() {
        match b["kind"].as_str().unwrap_or_default() {
            "list" => {
                for item in b["items"].as_array().into_iter().flatten() {
                    collect_parts(&item["children"], out)
                }
            }
            "quote" => collect_parts(&b["children"], out),
            "table" => {
                for row in b["rows"].as_array().into_iter().flatten() {
                    out.extend(row.as_array().into_iter().flatten().map(spans))
                }
            }
            "code" => out.push(field(b, "text")),
            "hr" | "activity" => {}
            _ => out.push(spans(&b["spans"])),
        }
    }
}

struct Message<'a> {
    user: bool,
    index: usize,
    part: usize,
    view: Entity<Desktop>,
    open_tools: &'a HashMap<(String, String), Value>,
    expanded: &'a HashSet<(usize, usize)>,
    turn_id: String,
    selection: &'a Selection,
    feedback: &'a Feedback,
}
impl Message<'_> {
    fn media(&self, items: &Value, compact: bool) -> Option<Div> {
        let items = items.as_array().filter(|a| !a.is_empty())?;
        let multiple = compact && items.iter().filter(|a| a["path"].is_string()).count() > 1;
        let mut cards = div()
            .flex()
            .flex_wrap()
            .gap(px(8.))
            .when(compact, |d| d.justify_end().mb(px(8.)))
            .when(!compact, |d| d.mt(px(4.)).mb(px(10.)));
        for (i, a) in items.iter().enumerate() {
            if let Some(path) = a["path"].as_str() {
                let path = std::path::PathBuf::from(path);
                let ratio = (a["width"].as_f64().unwrap_or(16.)
                    / a["height"].as_f64().unwrap_or(9.).max(1.))
                    as f32;
                let (width, height) = if multiple {
                    (136., 104.)
                } else {
                    let width = (260. * ratio).round().clamp(1., 360.);
                    (width, width / ratio.max(0.001))
                };
                let view = self.view.clone();
                cards = cards.child(
                    div()
                        .id(("attachment", i))
                        .w(px(width))
                        .max_w_full()
                        .h(px(height))
                        .rounded(px(if compact { 13. } else { 10. }))
                        .overflow_hidden()
                        .bg(rgb(if theme::light() { 0xfafafa } else { 0x0e0e0e }))
                        .border_1()
                        .border_color(rgb(if theme::light() { 0xe2e2e2 } else { 0x383838 }))
                        .cursor_pointer()
                        .child(
                            img(path.clone())
                                .size_full()
                                .rounded(px(if compact { 12. } else { 9. }))
                                .object_fit(if multiple {
                                    ObjectFit::Cover
                                } else {
                                    ObjectFit::Contain
                                }),
                        )
                        .on_click(move |_, w, cx| {
                            view.update(cx, |s, cx| {
                                s.open_preview(path.clone(), cx);
                                s.panel_focus.focus(w, cx);
                                cx.notify()
                            })
                        }),
                );
            } else if let Some(label) = a.as_str() {
                cards = cards.child(
                    div()
                        .flex()
                        .gap(px(6.))
                        .items_center()
                        .child(icon!("paperclip", 14.))
                        .child(label.to_owned()),
                );
            }
        }
        Some(cards)
    }
    fn inline(&mut self, spans: &Value) -> AnyElement {
        let mut text = String::new();
        let mut highlights = vec![];
        let mut fonts = vec![];
        let mut links = vec![];
        let mut urls = vec![];
        let i = self.index;
        let j = self.part;
        self.part += 1;
        let a = self.selection.start.min(self.selection.end);
        let b = self.selection.start.max(self.selection.end);
        for span in spans.as_array().into_iter().flatten() {
            let offset = text.len();
            text.push_str(span["text"].as_str().unwrap_or_default());
            if offset == text.len() {
                continue;
            }
            let mut style = HighlightStyle::default();
            if span["strong"] == true {
                style.font_weight = Some(FontWeight(630.));
                style.color = Some(crate::theme::color(0xeeeeee).into())
            }
            if span["em"] == true {
                style.font_style = Some(FontStyle::Italic)
            }
            if span["del"] == true {
                style.strikethrough = Some(StrikethroughStyle {
                    thickness: px(1.),
                    color: None,
                })
            }
            if span["code"] == true {
                style.background_color = Some(crate::theme::color(0x292929).into());
                fonts.push((offset..text.len(), "Menlo".into()))
            }
            if let Some(href) = span["href"].as_str() {
                links.push(offset..text.len());
                urls.push(href.to_string());
                style.color = Some(crate::theme::color(0x92b2ee).into());
                style.underline = Some(UnderlineStyle {
                    thickness: px(1.),
                    ..Default::default()
                });
            }
            let mut start = offset;
            for cut in [a, b] {
                if (i, j) == (cut.0, cut.1)
                    && cut.2 > start
                    && cut.2 < text.len()
                    && text.is_char_boundary(cut.2)
                {
                    let mut current = style;
                    if (i, j, start) >= a && (i, j, start) < b {
                        current.background_color = Some(theme::selection().into())
                    }
                    highlights.push((start..cut.2, current));
                    start = cut.2;
                }
            }
            if (i, j, start) >= a && (i, j, start) < b {
                style.background_color = Some(theme::selection().into())
            }
            highlights.push((start..text.len(), style));
        }
        let styled = StyledText::new(text)
            .with_highlights(highlights)
            .with_font_family_overrides(fonts);
        let layout = styled.layout().clone();
        let down = layout.clone();
        let view = self.view.clone();
        let drag = view.clone();
        let link_view = view.clone();
        let id = SharedString::from(format!("message-{i}-{j}"));
        div()
            .min_w_0()
            .cursor_text()
            .on_mouse_down(MouseButton::Left, move |e, w, cx| {
                let at = down.index_for_position(e.position).unwrap_or_else(|ix| ix);
                view.update(cx, |s, cx| {
                    s.feed_focus.focus(w, cx);

                    s.selection = Selection {
                        start: (i, j, at),
                        end: (i, j, at),
                        dragging: true,
                    };
                    if e.click_count >= 2 {
                        s.selection.start = (i, j, 0);
                        s.selection.end = (i, j, down.text().len());
                    }

                    cx.notify();
                })
            })
            .on_mouse_move(move |e, _, cx| {
                if !e.dragging() || !drag.read(cx).selection.dragging {
                    return;
                }
                let at = layout
                    .index_for_position(e.position)
                    .unwrap_or_else(|ix| ix);
                drag.update(cx, |s, cx| {
                    let sel = &mut s.selection;
                    sel.end = (i, j, at);
                    cx.notify()
                })
            })
            .child(
                InteractiveText::new(id, styled).on_click(links, move |ix, w, cx| {
                    let sel = &link_view.read(cx).selection;
                    if sel.start == sel.end {
                        if let Some(id) = urls[ix].strip_prefix("shun://task/") {
                            link_view.update(cx, |s, cx| s.select(id.to_owned(), w, cx));
                        } else {
                            cx.open_url(&urls[ix])
                        }
                    }
                }),
            )
            .into_any_element()
    }
    fn blocks(&mut self, blocks: &Value) -> Div {
        let mut out = div()
            .flex()
            .flex_col()
            .min_w_0()
            .when(!self.user, |d| d.w_full());
        let mut previous = 0_f32;
        for (number, b) in blocks.as_array().into_iter().flatten().enumerate() {
            let block = match b["kind"].as_str().unwrap_or_default() {
                "activity" => {
                    let key = (self.index, number);
                    let expanded = self.expanded.contains(&key);
                    let view = self.view.clone();
                    let children: Vec<_> = if expanded {
                        b["tools"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .map(|t| (self.turn_id.clone(), field(t, "id")))
                            .collect()
                    } else {
                        vec![]
                    };
                    let tools = b["tools"].as_array().map(Vec::as_slice).unwrap_or_default();
                    let (settled, total, live) = research_counts(tools);
                    let show_lines = total > 1 && (expanded || live);
                    let mut group = div()
                        .id(SharedString::from(format!(
                            "activity-{}-{number}",
                            self.turn_id
                        )))
                        .min_w_0()
                        .overflow_hidden()
                        .child(
                            base_row("summary")
                                .px(px(0.))
                                .h(px(31.))
                                .min_w_0()
                                .overflow_hidden()
                                .gap(px(8.))
                                .text_size(px(12.5))
                                .line_height(px(15.))
                                .font_weight(FontWeight(480.))
                                .text_color(crate::theme::color(0x929292))
                                .hover(|s| s.text_color(crate::theme::color(0xcbcbcb)))
                                .child(match b["category"].as_str() {
                                    Some("inspection" | "research") => icon!("search", 15.),
                                    Some("change") => icon!("file-pen-line", 15.),
                                    _ => icon!("square-terminal", 15.),
                                })
                                .child(
                                    if b["tools"].as_array().is_some_and(|tools| {
                                        tools.iter().any(|t| t["state"] == "running")
                                    }) {
                                        motion::swipe(
                                            field(b, theme::tr("title", "titleZh")),
                                            false,
                                        )
                                    } else {
                                        div()
                                            .min_w_0()
                                            .truncate()
                                            .child(field(b, theme::tr("title", "titleZh")))
                                    },
                                )
                                .child(
                                    div()
                                        .min_w_0()
                                        .flex_1()
                                        .truncate()
                                        .text_size(px(11.))
                                        .text_color(crate::theme::color(0x6d6d6d))
                                        .child(if show_lines {
                                            format!("{settled}/{total}")
                                        } else {
                                            field(b, theme::tr("detail", "detailZh"))
                                        }),
                                )
                                .child(if expanded {
                                    icon!("chevron-up", 13.)
                                } else {
                                    icon!("chevron-down", 13.)
                                })
                                .on_click(move |_, _, cx| {
                                    view.update(cx, |s, cx| {
                                        if !s.expanded.remove(&key) {
                                            s.expanded.insert(key);
                                        } else {
                                            for child in &children {
                                                s.open_tools.remove(child);
                                            }
                                        }
                                        s.remeasure_turn(key.0);
                                        cx.notify()
                                    })
                                }),
                        );
                    if show_lines {
                        group =
                            group.child(motion::research_bar(settled as f32 / total as f32, live));
                    }
                    if expanded || show_lines {
                        for (i, tool) in tools.iter().enumerate() {
                            let inner = (self.turn_id.clone(), field(tool, "id"));
                            let data = self.open_tools.get(&inner);
                            let handle = self.view.clone();
                            let shell = tool["shell"] == true;
                            let running = tool["state"] == "running";
                            let failed = tool["state"] == "error";
                            let toggle = move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                                handle.update(cx,|s,cx|{
                                    if s.open_tools.remove(&inner).is_none(){
                                        s.open_tools.insert(inner.clone(),Value::Null);
                                        let _=s.tx.send(json!({"op":"tool","id":s.selected,"target":inner.1,"text":inner.0}));
                                    }
                                    s.remeasure_turn(key.0);
                                    cx.notify()
                                })
                            };
                            if let Some(lines) = tool["lines"].as_array().filter(|v| !v.is_empty())
                            {
                                let mut batch = div().id(("research-batch", i)).min_w_0();
                                for line in lines {
                                    let (label, color) = match line["state"].as_str() {
                                        Some("done") => (theme::tr("Done", "完成"), 0x6fae82),
                                        Some("failed") => (theme::tr("Failed", "失败"), 0xc58962),
                                        Some("running") if running => {
                                            (theme::tr("Working", "进行中"), 0x8297df)
                                        }
                                        _ if running => (theme::tr("Queued", "等待中"), 0x909090),
                                        _ => (theme::tr("Stopped", "已停止"), 0x909090),
                                    };
                                    batch = batch.child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .h(px(26.))
                                            .pl(px(8.))
                                            .gap(px(4.))
                                            .min_w_0()
                                            .text_size(px(12.5))
                                            .child(motion::research_dot(
                                                color,
                                                running && line["state"] == "running",
                                            ))
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .truncate()
                                                    .text_color(theme::color(0xadadad))
                                                    .child(field(line, "question")),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(10.5))
                                                    .text_color(theme::color(color))
                                                    .child(label),
                                            )
                                            .when_some(line["seconds"].as_f64(), |row, t| {
                                                row.child(
                                                    div()
                                                        .text_color(theme::color(0x909090))
                                                        .child(format!("{t:.1}s")),
                                                )
                                            }),
                                    );
                                }

                                group = group.child(batch.when(expanded, |d| {
                                    d.cursor_pointer()
                                        .hover(|d| d.bg(theme::color(0x202020)))
                                        .on_click(toggle)
                                }));
                            } else if expanded {
                                let title = if shell {
                                    theme::tr(
                                        if running { "Running" } else { "Ran" },
                                        if running { "正在运行" } else { "已运行" },
                                    )
                                    .to_string()
                                } else {
                                    field(tool, theme::tr("title", "titleZh"))
                                };
                                group = group.child(
                                    base_row(("tool", i))
                                        .h(px(31.))
                                        .px(px(0.))
                                        .gap(px(8.))
                                        .min_w_0()
                                        .overflow_hidden()
                                        .text_size(px(12.5))
                                        .text_color(theme::color(0x909090))
                                        .child(match b["category"].as_str() {
                                            _ if shell => icon!("square-terminal", 15.),
                                            Some("research") => icon!("search", 15.),
                                            Some("inspection") => icon!("file", 15.),
                                            Some("change") => icon!("file-pen-line", 15.),
                                            _ => icon!("square-terminal", 15.),
                                        })
                                        .child(title)
                                        .child(
                                            div()
                                                .min_w_0()
                                                .flex_1()
                                                .truncate()
                                                .text_size(px(10.5))
                                                .text_color(theme::color(0x7a7a7a))
                                                .child(field(tool, "label")),
                                        )
                                        .when(running, |r| {
                                            r.child(
                                                div()
                                                    .text_color(theme::color(0xafb8dc))
                                                    .child(theme::tr("Running", "运行中")),
                                            )
                                        })
                                        .when(failed, |r| {
                                            r.child(
                                                div()
                                                    .text_color(theme::color(0xd77c7c))
                                                    .child(theme::tr("Failed", "失败")),
                                            )
                                        })
                                        .child(if data.is_some() {
                                            icon!("chevron-up", 13.)
                                        } else {
                                            icon!("chevron-down", 13.)
                                        })
                                        .on_click(toggle),
                                );
                            }
                            if let Some(data) = data {
                                let mut body = String::new();
                                if shell && let Some(cmd) = data["command"].as_str() {
                                    body = format!("$ {cmd}\n\n");
                                }
                                body.push_str(if data.is_null() {
                                    theme::tr("Loading…", "加载中…")
                                } else if data["unavailable"] == true {
                                    theme::tr("Output unavailable", "无法读取输出")
                                } else {
                                    data["output"].as_str().filter(|s| !s.is_empty()).unwrap_or(
                                        if running {
                                            "…"
                                        } else {
                                            theme::tr("No output", "无输出")
                                        },
                                    )
                                });
                                group = group.child(
                                    div()
                                        .mt(px(3.))
                                        .mb(px(10.))
                                        .rounded(px(9.))
                                        .border_1()
                                        .border_color(theme::color(0x292929))
                                        .bg(theme::color(0x161616))
                                        .text_color(theme::color(0x909090))
                                        .text_size(px(11.))
                                        .min_w_0()
                                        .overflow_hidden()
                                        .child(div().px(px(11.)).pt(px(8.)).child(if shell {
                                            "Shell"
                                        } else {
                                            theme::tr("Output", "输出")
                                        }))
                                        .child(
                                            div()
                                                .id(("tool-output", i))
                                                .max_h(px(240.))
                                                .overflow_y_scroll()
                                                .px(px(11.))
                                                .py(px(8.))
                                                .font_family(if cfg!(windows) {
                                                    "Consolas"
                                                } else if cfg!(target_os = "macos") {
                                                    "Menlo"
                                                } else {
                                                    "monospace"
                                                })
                                                .text_size(px(10.5))
                                                .line_height(px(16.3))
                                                .text_color(theme::color(0xcbcbcb))
                                                .child(body),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .justify_end()
                                                .items_center()
                                                .gap(px(4.))
                                                .px(px(11.))
                                                .pb(px(8.))
                                                .when(!running && !failed, |d| {
                                                    d.child(icon!("check", 12.))
                                                })
                                                .child(if failed {
                                                    theme::tr("Failed", "失败")
                                                } else if running {
                                                    theme::tr("Running", "运行中")
                                                } else {
                                                    theme::tr("Success", "成功")
                                                }),
                                        ),
                                );
                            }
                        }
                    }
                    div().child(group.children(self.media(&b["attachments"], false)))
                }
                "table" => {
                    let mut table = div()
                        .w_full()
                        .rounded(px(9.))
                        .border_1()
                        .border_color(crate::theme::color(0x404040))
                        .overflow_hidden()
                        .text_size(px(12.))
                        .line_height(px(19.));
                    for (i, cells) in b["rows"].as_array().into_iter().flatten().enumerate() {
                        let mut line = div()
                            .flex()
                            .w_full()
                            .when(i == 0, |d| {
                                d.bg(crate::theme::color(0x222222))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(crate::theme::color(0xececec))
                            })
                            .when(i % 2 == 0 && i > 0, |d| d.bg(crate::theme::color(0x1d1d1d)))
                            .when(i > 0, |d| {
                                d.border_t_1().border_color(crate::theme::color(0x303030))
                            });
                        for (j, cell) in cells.as_array().into_iter().flatten().enumerate() {
                            line = line.child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .py(px(7.))
                                    .px(px(10.))
                                    .when(j > 0, |d| {
                                        d.border_l_1().border_color(crate::theme::color(0x303030))
                                    })
                                    .when(b["align"][j] == "right", |d| d.text_right())
                                    .when(b["align"][j] == "center", |d| d.text_center())
                                    .child(self.inline(cell)),
                            )
                        }
                        table = table.child(line);
                    }
                    table
                }
                "list" => {
                    let mut list = div().flex().flex_col().gap(px(2.));
                    let items = b["items"].as_array().map_or(&[][..], Vec::as_slice);
                    let indent = list_indent(items, self.user);
                    let figures = FontFeatures(Arc::new(vec![("tnum".into(), 1)]));
                    for item in items {
                        let label = field(item, "label");
                        let tint = theme::color(if self.user { 0xababab } else { 0xcbcbcb });
                        let mut marker = div().flex_none().w(px(indent)).text_color(tint);
                        if label == "•" {
                            let level = b["level"].as_u64().unwrap_or(0);
                            let dot = div()
                                .size(px(4.5))
                                .ml(px(indent - 13.))
                                .mt(px(if self.user { 8.5 } else { 9. }))
                                .when(level < 2, |d| d.rounded_full())
                                .when(level == 1, |d| d.border_1().border_color(tint))
                                .when(level != 1, |d| d.bg(tint));
                            marker = marker.child(dot);
                        } else {
                            marker = marker
                                .text_right()
                                .when(label.ends_with('.'), |d| d.font_features(figures.clone()))
                                .pr(px(if label.ends_with('.') { 7. } else { 4. }))
                                .whitespace_nowrap()
                                .child(label);
                        }
                        list = list.child(
                            div()
                                .flex()
                                .child(marker)
                                .child(self.blocks(&item["children"]).flex_1().min_w_0()),
                        );
                    }
                    list
                }
                "quote" => self
                    .blocks(&b["children"])
                    .pl(px(12.))
                    .border_l_2()
                    .border_color(crate::theme::color(0x505050)),
                "hr" => div().h(px(1.)).bg(theme::color(0x2b2b2b)),
                "heading" => {
                    let size = match b["depth"].as_u64() {
                        Some(1) => 19.,
                        Some(2) => 17.,
                        _ => 15.,
                    };
                    div()
                        .font_family("Shun Serif 540")
                        .text_size(px(size))
                        .line_height(px(size * 1.18))
                        .text_color(crate::theme::color(0xeeeeee))
                        .child(self.inline(&b["spans"]))
                }
                "code" => {
                    let code = field(b, "text");
                    let content = self.inline(&json!([{"text":code}]));
                    let key = (self.index, self.part);
                    let copied = self.feedback.codes.contains_key(&key);
                    let view = self.view.clone();
                    div()
                        .rounded_md()
                        .bg(crate::theme::color(0x1e1e1e))
                        .p(px(12.))
                        .child(
                            div()
                                .flex()
                                .justify_between()
                                .items_center()
                                .child(field(b, "lang"))
                                .child(
                                    row(("code", self.part))
                                        .h(px(23.))
                                        .text_size(px(12.))
                                        .child(if copied { "Copied" } else { "Copy" })
                                        .on_click(move |_, _, cx| {
                                            view.update(cx, |s, cx| {
                                                s.copy_content(code.clone(), Some(key), cx)
                                            })
                                        }),
                                ),
                        )
                        .child(div().font_family("Menlo").text_size(px(13.)).child(content))
                }
                _ => div().child(self.inline(&b["spans"])),
            };
            // Adjacent markdown block margins collapse to the larger of the two.
            let (top, bottom) = match b["kind"].as_str().unwrap_or_default() {
                "hr" => (32., 32.),
                "heading" => (18., 11.),
                "table" => (7., 13.),
                "quote" => (8., 10.),
                "list" => (4., if self.user { 4. } else { 11. }),
                "activity" => (0., 0.),
                "text" => (0., 0.),
                _ => (0., if self.user { 0. } else { 9. }),
            };
            let gap = if number == 0 { 0. } else { previous.max(top) };
            previous = bottom;
            out = out.child(block.mt(px(gap)))
        }
        out
    }
}

pub(super) fn turn(view: Entity<Desktop>, index: usize, cx: &App) -> AnyElement {
    let state = view.read(cx);
    let turn = &state.turns[index];
    let mut msg = Message {
        user: turn["role"] == "user",
        index,
        part: 0,
        view: view.clone(),
        open_tools: &state.open_tools,
        expanded: &state.expanded,
        turn_id: field(turn, "id"),
        selection: &state.selection,
        feedback: &state.feedback,
    };
    let user = turn["role"] == "user";
    let raw = field(turn, "content");
    let attachments = msg.media(&turn["attachments"], user);
    let caption = user && attachments.is_some();
    let show_body = !caption
        || !raw.is_empty()
        || turn["blocks"]
            .as_array()
            .is_some_and(|blocks| !blocks.is_empty());
    let mut body = div()
        .min_w_0()
        .text_size(px(13.5))
        .line_height(px(21.87))
        .text_color(crate::theme::color(0xcbcbcb))
        .when(user, |d| {
            d.line_height(px(20.52))
                .max_w(relative(0.76))
                .rounded(px(if caption { 14. } else { 16. }))
                .rounded_br(px(4.))
                .border_1()
                .border_color(crate::theme::color(0x313131))
                .bg(crate::theme::color(0x212121))
                .py(px(if caption { 8. } else { 6. }))
                .px(px(12.))
                .text_color(crate::theme::color(0xe8e8e8))
        })
        .when(!user, |d| d.w_full());

    let waiting = state.running && turn["waiting"] == "now";
    if !waiting
        && raw.is_empty()
        && field(turn, "phase").is_empty()
        && turn["attachments"].as_array().is_none_or(Vec::is_empty)
        && turn["blocks"].as_array().is_none_or(Vec::is_empty)
    {
        return div().w_full().h(px(1.)).into_any_element();
    }
    if turn["blocks"].is_array() {
        body = body.child(msg.blocks(&turn["blocks"]));
    } else if !raw.is_empty() || turn["waiting"].is_null() {
        let content = if raw.is_empty() {
            field(turn, "phase")
        } else {
            raw.clone()
        };
        body = body.child(msg.inline(&json!([{"text":content}])));
    }
    if waiting {
        let phase = field(turn, "phase");
        let label = match phase.as_str() {
            "Generating changes" => theme::tr("Generating changes", "正在生成改动").to_owned(),
            "Preparing preview" => theme::tr("Preparing preview", "正在准备预览").to_owned(),
            "" | "Working" | "Thinking" => theme::tr("Thinking", "思考中").to_owned(),
            _ => phase.trim_end_matches('.').to_owned(),
        };
        let mut status = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .h(px(28.))
            .child(motion::swipe(label, true));
        if let Some(start) = turn["startedAt"].as_u64() {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64;
            let seconds = now.saturating_sub(start) / 1000;
            if seconds > 0 {
                let time = if seconds >= 60 {
                    format!("{}m {}s", seconds / 60, seconds % 60)
                } else {
                    format!("{seconds}s")
                };
                status = status.child(
                    div()
                        .text_color(theme::color(0x6d6d6d))
                        .text_size(px(12.))
                        .line_height(px(20.))
                        .relative()
                        .top(px(1.))
                        .child(time),
                );
            }
        }
        body = body.child(status);
    }
    if !state.personal()
        && let Some(seconds) = turn["elapsedSeconds"].as_u64()
    {
        let elapsed = if seconds >= 60 {
            format!("{}m {}s", seconds / 60, seconds % 60)
        } else {
            format!("{seconds}s")
        };
        body = body.child(
            div()
                .mt(px(8.))
                .text_size(px(11.5))
                .line_height(px(16.))
                .text_color(theme::color(0x858585))
                .child(format!("{} {elapsed}", theme::tr("Worked for", "耗时"))),
        );
    }
    let mut actions = div()
        .flex()
        .mt(px(6.))
        .h(px(25.))
        .opacity(0.)
        .group_hover("message", |s| s.opacity(1.));
    if !raw.is_empty() && turn["live"] != true {
        actions = actions.child(
            row(("copy", index))
                .h(px(25.))
                .gap(px(4.))
                .px(px(5.))
                .text_size(px(11.))
                .child(icon!("copy", 13.))
                .child(theme::tr("Copy", "复制"))
                .on_click(move |_, _, cx| {
                    view.update(cx, |s, cx| s.copy_content(raw.clone(), None, cx))
                }),
        );
    }
    if let Some(id) = turn["updateTask"].as_str() {
        let target = id.to_owned();
        let owner = msg.view.clone();
        body = div()
            .w_full()
            .my(px(12.))
            .py(px(16.))
            .px(px(20.))
            .rounded(px(12.))
            .bg(theme::color(0x1b1b1b))
            .child(
                div()
                    .text_size(px(11.))
                    .mb(px(10.))
                    .text_color(theme::color(0x929292))
                    .child(theme::tr("Update", "进展更新")),
            )
            .child(body)
            .child(
                div().flex().mt(px(8.)).child(
                    div()
                        .id("view-task")
                        .text_size(px(12.))
                        .text_color(theme::color(0x929292))
                        .cursor_pointer()
                        .hover(|d| d.text_color(theme::color(0xeeeeee)))
                        .child(theme::tr("View task", "查看任务"))
                        .on_click(move |_, w, cx| {
                            owner.update(cx, |s, cx| s.select(target.clone(), w, cx))
                        }),
                ),
            );
    }
    #[cfg(feature = "visual-check")]
    if index + 1 == state.turns.len() && std::env::args().any(|a| a == "--stream-check") {
        let dock = state.dock_height;
        let len = turn["content"].as_str().unwrap_or_default().len();
        body = body.child(
            canvas(
                |_, _, _| (),
                move |bounds, _, _, _| {
                    eprintln!(
                        "tail {} {} {} {} {}",
                        std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .unwrap()
                            .as_millis(),
                        len,
                        f32::from(bounds.top()),
                        f32::from(bounds.size.height),
                        f32::from(dock)
                    );
                },
            )
            .absolute()
            .inset_0(),
        );
    }
    let mut arrival = 1.;
    if let Some(at) = state.arrivals.get(&field(turn, "id")) {
        arrival = motion::ease(at.elapsed().as_secs_f32() / 0.28);
    }
    div()
        .relative()
        .top(px(6. * (1. - arrival)))
        .opacity(arrival)
        .when(arrival < 1., |d| {
            d.child(canvas(|_, _, _| (), |_, _, w, _| w.request_animation_frame()).absolute())
        })
        .w_full()
        .flex()
        .justify_center()
        .child(
            div()
                .max_w(px(876.))
                .px(px(28.))
                .id(("turn", index))
                .group("message")
                .w_full()
                .flex()
                .flex_col()
                .pt(px(if index == 0 && !state.personal() {
                    35.
                } else {
                    0.
                }))
                .pb(px(if user { 9. } else { 28. }))
                .when(user, |d| d.items_end())
                .children(attachments.map(|cards| cards.when(user, |d| d.max_w(relative(0.76)))))
                .when(show_body, |d| d.child(body))
                .when(
                    turn["updateTask"].is_null() && !field(turn, "content").is_empty(),
                    |d| d.child(actions),
                ),
        )
        .into_any_element()
}

#[::core::prelude::v1::test]
fn reverse_selection_includes_skipped_blocks_and_unicode() {
    let turns = vec![
        json!({"content":"你好"}),
        json!({"blocks":[{"kind":"list","items":[{"children":[{"spans":[{"text":"中间"}]}]}]},{"kind":"code","text":"end"}]}),
    ];
    let sel = Selection {
        start: (1, 1, 2),
        end: (0, 0, 3),
        dragging: false,
    };
    assert_eq!(sel.selected_text(&turns), "好\n中间\nen");
}

#[::core::prelude::v1::test]
fn list_gutter_fits_the_widest_number_at_each_level() {
    let items = [
        json!({"label":"9."}),
        json!({"label":"10."}),
        json!({"label":"100."}),
    ];
    assert_eq!(list_indent(&items[..1], false), 20.);
    assert_eq!(list_indent(&items[..2], false), 29.);
    assert_eq!(list_indent(&items, false), 38.);
    assert_eq!(list_indent(&[json!({"label":"•"})], true), 21.42);
}
