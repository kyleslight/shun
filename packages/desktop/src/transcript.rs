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
    pub(super) fn copy_content(
        &mut self,
        text: String,
        code: Option<(usize, usize)>,
        cx: &mut Context<Self>,
    ) {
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
    fn selected_text(&self, turns: &[Value], tasks: &[Value]) -> String {
        let (a, b) = (self.start.min(self.end), self.start.max(self.end));
        if a == b || b.0 >= turns.len() {
            return String::new();
        }
        let mut out = Vec::new();
        for (i, turn) in turns.iter().enumerate().take(b.0 + 1).skip(a.0) {
            let mut parts = vec![];
            if turn["blocks"].is_array() {
                collect_parts(&turn["blocks"], tasks, &mut parts)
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
    pub fn copy(&self, turns: &[Value], tasks: &[Value], cx: &mut App) {
        let text = self.selected_text(turns, tasks);
        if !text.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(text))
        }
    }
}

// Resolve bare task references from the current task list. Preserve authored
// Markdown labels and use the same text for selection offsets and rendering.
fn span_text<'a>(span: &'a Value, tasks: &'a [Value]) -> &'a str {
    let text = span["text"].as_str().unwrap_or_default();
    let Some(url) = span["href"].as_str() else { return text };
    let Some(id) = url.strip_prefix("shun://task/") else { return text };
    if !text.trim().is_empty() && text != "↗" && text != url {
        return text;
    }
    tasks.iter().find(|task| task["id"] == id)
        .and_then(|task| task["title"].as_str()).map(str::trim)
        .filter(|title| !title.is_empty() && *title != url && *title != "↗")
        .unwrap_or_else(|| theme::tr("Subtask", "子任务"))
}

#[::core::prelude::v1::test]
fn task_reference_uses_the_visible_title_for_selection() {
    let tasks = [json!({"id":"abc","title":"安装 OpenSSH"})];
    let link = json!({"href":"shun://task/abc","text":"↗"});
    assert_eq!(span_text(&link, &tasks), "安装 OpenSSH");
    assert_eq!(span_text(&link, &[]), theme::tr("Subtask", "子任务"));
    assert_eq!(span_text(&json!({"href":"shun://task/abc","text":"查看进度"}), &tasks), "查看进度");
    let turns = [json!({"blocks":[{"kind":"paragraph","spans":[{"text":"在"},link,{"text":"里"}]}]})];
    let sel = Selection { start: (0, 0, "在".len()), end: (0, 0, "在安装 OpenSSH".len()), dragging: false };
    assert_eq!(sel.selected_text(&turns, &tasks), "安装 OpenSSH");
}

// Rebuild only on copy. Pointer events can skip whole blocks and virtualized rows.
fn collect_parts(blocks: &Value, tasks: &[Value], out: &mut Vec<String>) {
    let spans = |v: &Value| {
        v.as_array()
            .into_iter()
            .flatten()
            .map(|s| span_text(s, tasks))
            .collect::<String>()
    };
    for b in blocks.as_array().into_iter().flatten() {
        match b["kind"].as_str().unwrap_or_default() {
            "list" => {
                for item in b["items"].as_array().into_iter().flatten() {
                    collect_parts(&item["children"], tasks, out)
                }
            }
            "quote" => collect_parts(&b["children"], tasks, out),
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
    tasks: &'a [Value],
    chat: bool,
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
                    (136., 136.)
                } else {
                    let width = (260. * ratio).round().clamp(1., 360.);
                    (width, width / ratio.max(0.001))
                };
                let view = self.view.clone();
                cards = cards.child(
                    div()
                        .id(("attachment", i))
                        .on_mouse_down(MouseButton::Right, crate::preview::image_menu(path.clone()))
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
        let mut chips = Vec::new();
        // Display-only padding. Selection and clipboard offsets use the original UTF-8 bytes.
        let mut pads = Vec::new();
        const PAD: &str = "\u{2002}";

        let mut links = vec![];
        let mut urls = vec![];
        let i = self.index;
        let j = self.part;
        self.part += 1;
        let a = self.selection.start.min(self.selection.end);
        let b = self.selection.start.max(self.selection.end);
        for span in spans.as_array().into_iter().flatten() {
            let value = span_text(span, self.tasks);
            if value.is_empty() {
                continue;
            }
            let offset = text.len();
            let logical = offset - pads.len() * PAD.len();
            let code = span["code"] == true;
            if code {
                pads.push(text.len());
                text.push_str(PAD);
            }
            text.push_str(value);
            if code {
                pads.push(text.len());
                text.push_str(PAD);
                // Font overrides apply to whole runs, including both display-only pads.
                let mono = theme::mono();
                fonts.push((offset..text.len(), mono.into()));
                chips.push(offset..text.len());
            }
            let mut style = HighlightStyle::default();
            if code {
                style.font_weight = Some(FontWeight::NORMAL);
                style.color = Some(theme::color(0xd5d5d5).into());
            }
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
            let display = |mut cut: (usize, usize, usize)| {
                cut.2 = if cut.2 <= logical {
                    offset
                } else if cut.2 >= logical + value.len() {
                    text.len()
                } else {
                    offset + if code { PAD.len() } else { 0 } + cut.2 - logical
                };
                cut
            };
            let (a, b) = (display(a), display(b));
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
        let paint = layout.clone();
        let logical = move |at: usize| at - pads.partition_point(|&pad| pad < at) * PAD.len();
        let press = logical.clone();
        let view = self.view.clone();
        let drag = view.clone();
        let link_view = view.clone();
        let id = SharedString::from(format!("message-{i}-{j}"));
        div()
            .min_w_0()
            .cursor_text()
            .on_mouse_down(MouseButton::Left, move |e, w, cx| {
                let at = press(down.index_for_position(e.position).unwrap_or_else(|ix| ix));
                view.update(cx, |s, cx| {
                    s.feed_focus.focus(w, cx);

                    s.selection = Selection {
                        start: (i, j, at),
                        end: (i, j, at),
                        dragging: true,
                    };
                    if e.click_count >= 2 {
                        s.selection.start = (i, j, 0);
                        s.selection.end = (i, j, press(down.text().len()));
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
                    sel.end = (i, j, logical(at));
                    cx.notify()
                })
            })
            .relative()
            .when(!chips.is_empty(), |d| {
                d.child(
                    canvas(
                        |_, _, _| (),
                        move |_, _, w, _| {
                            let origin = paint.bounds().origin;
                            let h = paint.line_height();
                            let mut y = origin.y;
                            let mut base = 0;
                            for line in paint.line_layouts() {
                                let raw = &line.unwrapped_layout;
                                let mut start = 0;
                                for end in line
                                    .wrap_boundaries()
                                    .iter()
                                    .map(|b| raw.runs[b.run_ix].glyphs[b.glyph_ix].index)
                                    .chain(std::iter::once(line.len()))
                                {
                                    for chip in &chips {
                                        let l = chip.start.max(base + start);
                                        let r = chip.end.min(base + end);
                                        if l >= r {
                                            continue;
                                        }
                                        let x = raw.x_for_index(l - base);
                                        let width = raw.x_for_index(r - base) - x;
                                        let rect = Bounds::new(
                                            point(
                                                origin.x + x - raw.x_for_index(start),
                                                y + px(1.5),
                                            ),
                                            size(width, h - px(3.)),
                                        );
                                        w.paint_quad(
                                            fill(rect, rgba(if theme::light() { 0x0000000c } else { 0xffffff10 })).corner_radii(px(4.)),
                                        );
                                    }
                                    start = end;
                                    y += h;
                                }
                                base += line.len() + 1;
                            }
                        },
                    )
                    .absolute()
                    .inset_0(),
                )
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
        self.render_blocks(blocks.as_array().map(Vec::as_slice).unwrap_or_default(), 0)
    }
    fn render_blocks(&mut self, blocks: &[Value], base: usize) -> Div {
        let mut out = div()
            .flex()
            .flex_col()
            .min_w_0()
            .when(!self.user && !self.chat, |d| d.w_full());
        let mut previous = 0_f32;
        for (offset, b) in blocks.iter().enumerate() {
            let number = base + offset;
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
                                for (line_index, line) in lines.iter().enumerate() {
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
                                            .id(("research-line", line_index))
                                            .h(px(26.))
                                            .px(px(8.))
                                            .rounded(px(7.))
                                            .when(expanded, |d| {
                                                d.hover(|d| d.bg(theme::color(0x202020)))
                                            })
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

                                group = group.child(
                                    batch.when(expanded, |d| d.cursor_pointer().on_click(toggle)),
                                );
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
                                                .font_family(theme::mono())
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
                "table" if self.chat && b["rows"].as_array().is_some_and(|rows| rows.len() > 1) => {
                    let mut paragraphs = div().flex().flex_col().gap(px(7.));
                    for cells in b["rows"].as_array().into_iter().flatten().skip(1) {
                        let mut parts = Vec::new();
                        for (column, cell) in cells.as_array().into_iter().flatten().enumerate() {
                            if column > 0 { parts.push(json!({"text":" · "})); }
                            if let Some(header) = b["rows"][0][column].as_array() {
                                parts.extend(header.iter().cloned());
                                parts.push(json!({"text":" "}));
                            }
                            parts.extend(cell.as_array().into_iter().flatten().cloned());
                        }
                        paragraphs = paragraphs.child(self.inline(&Value::Array(parts)));
                    }
                    paragraphs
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
                        .child(div().font_family(crate::theme::mono()).text_size(px(13.)).child(content))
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
            let gap = if offset == 0 { 0. } else { previous.max(top) };
            previous = bottom;
            out = out.child(block.mt(px(gap)))
        }
        out
    }
}

fn chat_bubble(user: bool) -> Div {
    let surface = if user {
        theme::tinted(theme::color(0x212121), if theme::light() { 0.13 } else { 0.16 })
    } else {
        theme::color(0x1d1d1d)
    };
    div()
        .min_w_0()
        .max_w(relative(if user { 0.78 } else { 0.86 }))
        .text_size(px(14.))
        .line_height(px(21.))
        .text_color(theme::color(0xe8e8e8))
        .rounded(px(18.))
        .bg(surface)
        .px(px(14.))
        .py(px(8.))
}

fn message_menu(
    body: Div,
    state: &Desktop,
    view: Entity<Desktop>,
    index: usize,
    start: usize,
    end: usize,
) -> Div {
    #[cfg(feature = "visual-check")]
    let body = body.when(index == 1 && start == 0, |d| {
        d.relative().child(visual::measure(&visual::BUBBLE))
    });
    #[cfg(feature = "visual-check")]
    let body = body.when(index == 3 && state.turns[index]["live"] == false, |d| {
        d.relative().child(visual::measure(&visual::FINAL_REPLY))
    });
    let key = format!(
        "{}:{}:{start}",
        state.selected,
        field(&state.turns[index], "id")
    );
    let auto = if start == 0 && state.turns[index]["role"] == "user" {
        state.turns.get(index+1).and_then(|reply| {
            reply["reaction"].as_str().map(str::to_owned)
                .or_else(|| received(&state.turns, index).then(|| "👀".to_string()))
        })
    } else { None };
    let body = body.when_some(state.ui.reactions.get(&key).or(auto.as_ref()), |d, emoji| {
        let user = state.turns[index]["role"] == "user";
        let eyes = user && emoji == "👀" && received(&state.turns, index);
        let badge = div().absolute()
            .rounded_full().border_2().border_color(theme::color(0x141414))
            .bg(theme::color(0x333333)).flex().items_center().justify_center()
            .child(emoji.clone());
        let place = move |badge: Div, t: f32| {
            let x = 1. - t;
            let scale = 1. - 0.35 * x.powi(2) * (1. - 3.8 * t);
            let half = 12.5 * scale;
            badge.size(px(half * 2.)).top(px(1.5 - half + 3. * x * x))
                .when_else(user, |d| d.left(px(3.5 - half)), |d| d.right(px(3.5 - half)))
                .text_size(px(13. * scale)).opacity((t * 4.).min(1.))
        };
        let wrapper = d.relative().mt(px(9.));
        if eyes {
            wrapper.child(badge.with_animation(
                (SharedString::from(key.clone()), index),
                Animation::new(Duration::from_millis(290)), place))
        } else {
            wrapper.child(place(badge, 1.))
        }
    });
    body.on_mouse_down(MouseButton::Right, move |e, _, cx| {
        cx.stop_propagation();
        view.update(cx, |s, cx| {
            let Some(turn) = s.turns.get(index) else {
                return;
            };
            let id = field(turn, "id");
            let mut content = field(turn, "content");

            if let Some(blocks) = turn["blocks"].as_array() {
                if start != 0 || end < blocks.len() {
                    if let Some(group) = blocks.get(start..end) {
                        let mut parts = Vec::new();
                        collect_parts(&Value::Array(group.to_vec()), &s.tasks, &mut parts);
                        content = parts.join("\n");
                    }
                }
            }
            if content.is_empty() {
                return;
            }
            s.ui.anchor = e.position;
            s.panel("message-actions", cx);
            s.ui.data = json!({"id":id,"text":content,"reaction":key});
        })
    })
}

fn received(turns: &[Value], index: usize) -> bool {
    let Some([user, reply]) = turns.get(index..) else {
        return false;
    };
    user["role"] == "user"
        && reply["role"] == "assistant"
        && reply["live"] == true
        && reply["requestSent"] == true
        && reply["error"] != true
        && reply["blocks"].as_array().is_none_or(Vec::is_empty)
        && reply["content"].as_str().is_none_or(str::is_empty)
}

pub(super) fn turn(view: Entity<Desktop>, index: usize, cx: &App) -> AnyElement {
    let state = view.read(cx);
    let turn = &state.turns[index];
    let chat = state.personal();
    let mut msg = Message {
        tasks: &state.tasks,
        chat,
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
        .when(!user && !chat, |d| d.w_full());

    let waiting = state.running && turn["waiting"] == "now";
    if !waiting
        && raw.is_empty()
        && field(turn, "phase").is_empty()
        && turn["attachments"].as_array().is_none_or(Vec::is_empty)
        && turn["blocks"].as_array().is_none_or(Vec::is_empty)
    {
        return div().w_full().h(px(1.)).into_any_element();
    }
    if chat && user {
        body = chat_bubble(true).when(caption, |d| d.mt(px(4.)))
            .when_some(turn["quote"].as_str(), |d, quote| {
                d.flex().flex_col().gap(px(4.)).child(
                    div().border_l_2().border_color(theme::color(0x999999)).pl(px(8.))
                        .text_color(theme::color(0xcccccc)).text_size(px(13.)).line_height(px(19.))
                        .max_h(px(38.)).overflow_hidden().child(quote.to_owned())
                )
            });
    }
    if chat && !user {
        body = div().w_full().flex().flex_col().items_start().gap(px(5.));
        let blocks = turn["blocks"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        let mut start = 0;
        while start < blocks.len() {
            let activity = blocks[start]["kind"] == "activity";
            let mut end = start + 1;
            while end < blocks.len() && (blocks[end]["kind"] == "activity") == activity {
                end += 1;
            }
            if !activity {
                let group = msg.render_blocks(&blocks[start..end], start);
                let bubble = chat_bubble(false)
                    .when(turn["error"] == true, |d| d.max_w_full())
                    .child(group);
                body = body.child(message_menu(bubble, state, view.clone(), index, start, end));
            }
            start = end;
        }
        if blocks.is_empty()
            && turn["taskCards"].as_array().is_none_or(Vec::is_empty)
            && (!raw.is_empty() || turn["error"] == true)
        {
            let text = if raw.is_empty() {
                theme::tr("Couldn’t reply", "回复失败").to_owned()
            } else {
                raw.clone()
            };
            body = body.child(message_menu(
                chat_bubble(false).child(msg.inline(&json!([{"text":text}]))),
                state,
                view.clone(),
                index,
                0,
                usize::MAX,
            ));
        }
    } else if turn["blocks"].is_array() {
        body = body.child(msg.blocks(&turn["blocks"]));
    } else if !raw.is_empty() || turn["waiting"].is_null() {
        let content = if raw.is_empty() {
            field(turn, "phase")
        } else {
            raw.clone()
        };
        body = body.child(msg.inline(&json!([{"text":content}])));
    }
    if chat && user && !raw.is_empty() {
        body = message_menu(body, state, view.clone(), index, 0, usize::MAX);
    }
    if chat && !user && turn["live"] == true {
        let tools = || turn["blocks"].as_array().into_iter().flatten().rev()
            .flat_map(|b| b["tools"].as_array().into_iter().flatten().rev());
        let tool = tools().find(|t| t["state"] == "running");
        let progress = tool.map(|t| &t["progress"]).unwrap_or(&Value::Null);
        let target = field(progress, "progressTarget");
        let count = field(progress, "progressCount");
        let chinese = theme::chinese() || target.chars().any(|c| ('一'..='鿿').contains(&c));
        let mut label = field(progress, if chinese { "progressZh" } else { "progressEn" });
        if !target.is_empty() {
            if !chinese || target.is_ascii() { label.push(' '); }
            label.push_str(&target);
        }
        let status = div().flex().max_w_full().items_center().h(px(37.)).gap(px(9.));
        if !label.is_empty() {
            body = body.child(
                status
                    .child(img(state.mark.clone()).size(px(22.)).flex_none())
                    .child(motion::swipe(label, true))
                    .when(!count.is_empty(), |d| {
                        d.child(div().flex_none().text_size(px(12.))
                            .text_color(theme::color(0xd0d0d0)).child(count))
                    }),
            );
        } else if waiting {
            body = body.child(status.child(
                chat_bubble(false).max_w(px(53.)).w(px(53.)).flex_none()
                    .flex().items_center().justify_center().child(motion::typing()),
            ));
        }
    } else if waiting {
        let phase = field(turn, "phase");
        let label = match phase.as_str() {
            "Generating changes" => theme::tr("Generating changes", "正在生成改动").to_owned(),
            "Reconnecting to model" => {
                theme::tr("Reconnecting to model", "正在重新连接模型").to_owned()
            }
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
    let retry = !user
        && turn["error"] == true
        && turn["live"] != true
        && index + 1 == state.turns.len()
        && index > 0
        && state.turns[index - 1]["role"] == "user"
        && !state.running
        && !state.pending.contains(&state.selected);
    let mut actions = div()
        .flex()
        .mt(px(6.))
        .h(px(25.))
        .opacity(if retry { 1. } else { 0. })
        .group_hover("message", |s| s.opacity(1.));
    if retry {
        let owner = msg.view.clone();
        let target = field(turn, "id");
        let task = state.selected.clone();
        actions = actions.child(
            {
                let button = row(("retry", index));
                #[cfg(feature = "visual-check")]
                let button = button.child(visual::measure(&visual::RETRY));
                button
            }
            .h(px(25.))
            .gap(px(5.))
            .px(px(6.))
            .text_size(px(11.))
            .child(icon!("refresh-cw", 13.))
            .when(!chat, |d| d.child(theme::tr("Retry", "重试")))
            .on_click(move |_, _, cx| {
                owner.update(cx, |s, cx| {
                    if s.selected != task
                        || s.running
                        || !s.online
                        || s.sequence.is_none()
                        || !s
                            .turns
                            .last()
                            .is_some_and(|t| t["id"] == target && t["error"] == true)
                        || !s.pending.insert(task.clone())
                    {
                        return;
                    }
                    s.error.remove(&task);
                    if s.tx
                        .send(json!({"op":"retry","id":task,"target":target}))
                        .is_err()
                    {
                        s.pending.remove(&task);
                        s.error.insert(task.clone());
                    }
                    cx.notify();
                })
            }),
        );
    }
    if !chat && !raw.is_empty() && turn["live"] != true {
        let view = view.clone();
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
    let deliveries = turn["documents"].as_array().into_iter().flatten()
        .chain(turn["richCards"].as_array().into_iter().flatten());
    for (n, card) in deliveries.enumerate() {
        let file = card.as_str().unwrap_or_default();
        let site = card["url"].as_str().map(str::to_owned);
        let svg = card["svg"].as_str().map(str::to_owned);
        let path = std::path::PathBuf::from(file);
        let name = if site.is_some() { card["title"].as_str().unwrap_or_default().to_owned() }
            else if svg.is_some() { "Illustration.svg".to_owned() }
            else { path.file_name().unwrap_or_default().to_string_lossy().into_owned() };
        let ext = path.extension().unwrap_or_default().to_string_lossy().to_uppercase();
        let ext = if site.is_some() { card["host"].as_str().unwrap_or_default().to_owned() }
            else if svg.is_some() { "SVG".to_owned() }
            else if matches!(ext.as_str(), "DOCX" | "DOC") { "Word".to_owned() } else { ext };
        let tint = match ext.as_str() {
            _ if site.is_some() => 0x247c79,
            "PPTX" | "PPT" => 0xd85431, "PDF" => 0xd74348, "XLSX" | "XLS" => 0x198756, _ => 0x3975cb,
        };
        let vector = ext == "SVG";
        if vector || matches!(ext.as_str(), "PNG" | "JPG" | "JPEG" | "WEBP") {
            let sibling = |suffix: &str| turn["documents"].as_array().into_iter().flatten()
                .filter_map(Value::as_str).map(std::path::Path::new)
                .find(|other| other.parent() == path.parent() && other.file_stem() == path.file_stem()
                    && other.extension().is_some_and(|e| e.eq_ignore_ascii_case(suffix)))
                .map(std::path::Path::to_path_buf);
            if ext == "PNG" && sibling("svg").is_some() { continue; }
            let alternate = if vector { sibling("png") } else { None };
            let source: ImageSource = if let Some(xml) = &svg {
                Arc::new(Image::from_bytes(ImageFormat::Svg, xml.as_bytes().to_vec())).into()
            } else {
                path.clone().into()
            };
            let viewer = view.clone();
            body = body.child(div().id(("drawing", n)).mt(px(5.)).w(px(360.)).max_w_full().h(px(360.))
                .rounded(px(16.)).overflow_hidden().bg(rgb(0xffffff)).cursor_pointer()
                .child(img(source.clone()).size_full().rounded(px(16.)).object_fit(ObjectFit::Contain))
                .on_click(move |_, w, cx| {
                    viewer.update(cx, |s, cx| {
                        if vector {
                            s.open_vector(source.clone(), path.clone(), svg.clone(), alternate.clone());
                        } else {
                            s.open_preview(path.clone(), cx);
                        }
                        s.panel_focus.focus(w, cx);
                        cx.notify()
                    });
                }));
            continue;
        }
        body = body.child(div().flex().mt(px(4.)).child(
            row(("document", n)).max_w_full()
                .w(px(316.)).h(px(64.)).rounded(px(16.))
                    .bg(theme::color(0x242424)).px(px(13.))
                    .child(div().w(px(34.)).h(px(39.)).flex_none().rounded(px(8.)).bg(rgb(tint))
                        .text_color(rgb(0xffffff)).flex().items_center().justify_center().child(if site.is_some() { icon!("monitor", 20.) } else { icon!("file", 20.) }))
                    .child(div().flex_1().min_w_0().flex().flex_col()
                        .child(div().truncate().text_size(px(14.)).text_color(theme::color(0xe8e8e8)).child(name))
                        .child(div().truncate().text_size(px(11.)).child(ext)))
                    .child(icon!("chevron-right", 13.))
                .on_click(move |_, _, cx| {
                    if let Some(url) = &site {
                        cx.open_url(url);
                    } else {
                        cx.open_with_system(&path);
                    }
                })
        ));
    }
    let targets = turn["taskCards"].as_array().into_iter().flatten()
        .filter_map(Value::as_str)
        .filter(|id| turn["updateTask"] != *id)
        .chain(turn["updateTask"].as_str())
        .filter(|id| !chat || !state.turns.get(index + 1).is_some_and(|next| {
            next["updateTask"] == *id || next["taskCards"].as_array().is_some_and(|cards| cards.iter().any(|card| card == *id))
        })).collect::<Vec<_>>();
    for (n, id) in targets.iter().enumerate() {
        let owner = msg.view.clone();
        let target = id.to_string();
        let label = theme::tr("View task", "查看任务");
        let title = {
            state.tasks.iter().find(|t| t["id"] == *id)
                .and_then(|t| t["title"].as_str()).filter(|s| !s.trim().is_empty()).map(str::to_owned)
                .unwrap_or_else(|| if targets.len() == 1 { label.to_owned() } else { format!("{label} {}", n + 1) })
        };
        let button = row(("task-card", n));
        #[cfg(feature = "visual-check")]
        let button = button.child(visual::measure(&visual::CARD));
        body = body.child(div().flex().child(
            button.max_w_full().h(px(36.)).px(px(10.)).rounded(px(10.))
                .bg(theme::color(0x292929)).border_1().border_color(theme::color(0x363636))
                .text_size(px(12.)).text_color(theme::color(0xaaaaaa))
                .child(icon!("message-circle", 14.))
                .child(div().min_w_0().truncate().child(title))
                .child(icon!("chevron-right", 12.))
                .on_click(move |_, w, cx| {
                    owner.update(cx, |s, cx| s.select(target.clone(), w, cx))
                }),
        ));
    }
    let actions = if chat && retry {
        let arrow = actions.mt(px(0.)).flex_none();
        body = div()
            .w_full()
            .flex()
            .items_center()
            .gap(px(4.))
            .child(body.w_auto().min_w_0().flex_shrink(1.))
            .child(arrow);
        None
    } else {
        Some(actions)
    };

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
                .pb(px(if chat {
                    if state
                        .turns
                        .get(index + 1)
                        .is_some_and(|t| t["role"] == turn["role"])
                    {
                        5.
                    } else {
                        16.
                    }
                } else if user {
                    9.
                } else {
                    28.
                }))
                .when(chat, |d| d.items_start())
                .when(user, |d| d.items_end())
                .children(attachments.map(|cards| cards.when(user, |d| d.max_w(relative(0.76)))))
                .when(show_body, |d| d.child(body))
                .when(
                    !chat
                        && turn["updateTask"].is_null()
                        && (retry || !field(turn, "content").is_empty()),
                    |d| d.children(actions),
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
    assert_eq!(sel.selected_text(&turns, &[]), "好\n中间\nen");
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

#[::core::prelude::v1::test]
fn receipt_only_until_the_latest_reply_starts() {
    let mut turns = vec![json!({"role":"user","attachments":[{}]})];
    assert!(!received(&turns, 0));
    turns.push(json!({"role":"assistant","live":true,"content":""}));
    assert!(!received(&turns, 0));
    turns[1]["requestSent"] = json!(true);
    assert!(received(&turns, 0));
    turns[1]["content"] = json!("好");
    assert!(!received(&turns, 0));
    turns[1]["content"] = json!("");
    turns[1]["error"] = json!(true);
    assert!(!received(&turns, 0));
}
