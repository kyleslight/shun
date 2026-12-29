use super::*;
use chrome::button;
use std::{sync::mpsc, thread};

pub(super) struct Panel {
    tx: mpsc::Sender<Value>,
    blink: motion::Caret,
    _keys: Subscription,
    focus: FocusHandle,
    pub frame: Value,
    grid: (usize, usize),
    pub full: bool,
    pub height: f32,
    pub drag: Option<(f32, f32)>,
}

fn stream() -> (mpsc::Sender<Value>, async_channel::Receiver<Value>) {
    let (tx, input) = mpsc::channel::<Value>();
    let (out, rx) = async_channel::bounded(2);
    thread::spawn(move || {
        if shun_services::terminal::run(input, &out).is_err() {
            let _ = out.send_blocking(json!({"error":true}));
        }
    });
    (tx, rx)
}

fn key_data(k: &Keystroke) -> Option<String> {
    let key = k.key.as_str();
    if k.modifiers.platform {
        return None;
    }
    if k.modifiers.control && key.len() == 1 && key.as_bytes()[0].is_ascii_alphabetic() {
        return Some(((key.as_bytes()[0] & 31) as char).to_string());
    }
    let code = match key {
        "enter" => "\r",
        "tab" if k.modifiers.shift => "\x1b[Z",
        "tab" => "\t",
        "backspace" => "\x7f",
        "escape" => "\x1b",
        "space" => " ",
        "up" => "\x1b[A",
        "down" => "\x1b[B",
        "right" => "\x1b[C",
        "left" => "\x1b[D",
        "home" => "\x1b[H",
        "end" => "\x1b[F",
        "delete" => "\x1b[3~",
        "pageup" => "\x1b[5~",
        "pagedown" => "\x1b[6~",
        _ => {
            return k
                .key_char
                .clone()
                .or_else(|| (key.chars().count() == 1).then(|| key.to_owned()));
        }
    };
    Some(code.into())
}

fn color(n: u32, direct: bool) -> Hsla {
    let palette = [
        0x242424, 0xcd3131, 0x0dbc79, 0xe5e510, 0x418aea, 0xbc3fbc, 0x11a8cd, 0xe5e5e5, 0x767676,
        0xf14c4c, 0x23d18b, 0xf5f543, 0x3b8eea, 0xd670d6, 0x29b8db, 0xffffff,
    ];
    rgb(if direct {
        n
    } else if n < 16 {
        palette[n as usize]
    } else if n < 232 {
        let c = |i| if i == 0 { 0 } else { 55 + 40 * i };
        let i = n - 16;
        (c(i / 36) << 16) | (c(i / 6 % 6) << 8) | c(i % 6)
    } else {
        (8 + (n - 232) * 10) * 0x010101
    })
    .into()
}
fn styled_line(row: &Value) -> StyledText {
    let mut text = String::new();
    let mut styles = vec![];
    for span in row.as_array().into_iter().flatten() {
        let start = text.len();
        text.push_str(span["text"].as_str().unwrap_or_default());
        let p = span["style"]
            .as_str()
            .unwrap_or_default()
            .split(',')
            .map(|v| v.parse::<u32>().ok())
            .collect::<Vec<_>>();
        if let [fg, bg, bold, italic, underline, invert, frgb, brgb] = p.as_slice() {
            let mut style = HighlightStyle {
                color: fg.map(|n| color(n, frgb.unwrap_or_default() != 0)),
                background_color: bg.map(|n| color(n, brgb.unwrap_or_default() != 0)),
                ..Default::default()
            };
            if bold.unwrap_or_default() != 0 {
                style.font_weight = Some(FontWeight::BOLD)
            }
            if italic.unwrap_or_default() != 0 {
                style.font_style = Some(FontStyle::Italic)
            }
            if underline.unwrap_or_default() != 0 {
                style.underline = Some(UnderlineStyle {
                    thickness: px(1.),
                    ..Default::default()
                })
            }
            if invert.unwrap_or_default() != 0 {
                let fg = style
                    .color
                    .replace(style.background_color.unwrap_or(rgb(0x141414).into()));
                style.background_color = Some(fg.unwrap_or(rgb(0xe5e5e5).into()))
            }
            styles.push((start..text.len(), style))
        }
    }
    StyledText::new(text).with_highlights(styles)
}

impl Desktop {
    pub fn toggle_terminal(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.terminal.take().is_some() {
            self.drafts[&self.selected].focus_handle(cx).focus(w, cx);
            cx.notify();
            return;
        }
        let Some(task) = self.current() else { return };
        let workspace = field(task, "workspace");
        if workspace.is_empty() {
            return;
        }
        let (tx, rx) = stream();
        let focus = cx.focus_handle();
        focus.focus(w, cx);
        let input = tx.clone();
        let key_focus = focus.clone();
        let keys = cx.intercept_keystrokes(move |event, w, cx| {
            if !key_focus.is_focused(w) {
                return;
            }
            let key = &event.keystroke;
            let paste = key.modifiers.platform && key.key == "v";
            let data = if paste {
                cx.read_from_clipboard().and_then(|item| item.text())
            } else {
                key_data(key)
            };
            if let Some(data) = data {
                let _ = input.send(json!({"op":"write","data":data,"paste":paste}));
                w.prevent_default();
                cx.stop_propagation()
            }
        });
        self.terminal = Some(Panel {
            blink: Default::default(),
            _keys: keys,
            tx,
            focus: focus.clone(),
            frame: Value::Null,
            grid: (0, 0),
            full: false,
            height: (f32::from(w.viewport_size().height) * 0.42)
                .round()
                .clamp(260., 520.),
            drag: None,
        });
        cx.spawn(async move |this, cx| {
            while let Ok(frame) = rx.recv().await {
                if this
                    .update(cx, |s, cx| {
                        let Some(t) = &mut s.terminal else {
                            return false;
                        };
                        if t.focus != focus {
                            return false;
                        }
                        if frame["x"] != t.frame["x"] || frame["y"] != t.frame["y"] {
                            t.blink.reset();
                        }
                        t.frame = frame;
                        cx.notify();
                        true
                    })
                    .ok()
                    != Some(true)
                {
                    return;
                }
            }
            let _ = this.update(cx, |s, cx| {
                if let Some(t) = &mut s.terminal
                    && t.focus == focus
                    && t.frame["exited"] != true
                {
                    t.frame = json!({"error":true});
                    cx.notify()
                }
            });
        })
        .detach();
        cx.notify()
    }
    pub fn terminal_panel(&mut self, w: &Window, cx: &Context<Self>) -> impl IntoElement {
        let workspace = self
            .current()
            .map(|t| field(t, "workspace"))
            .unwrap_or_default();
        let rail = self.rail_width();
        let t = self.terminal.as_mut().unwrap();
        let size = w.viewport_size();
        let height = if t.full {
            f32::from(size.height) - 48.
        } else {
            t.height.min(f32::from(size.height) - 96.)
        }
        .max(80.);
        let width = f32::from(size.width) - rail - if self.sidebar { self.ui.width } else { 0. };
        let grid = (
            ((width - 18.) / 7.53).floor().clamp(2., 500.) as usize,
            ((height - 48.) / 16.).floor().clamp(1., 300.) as usize,
        );
        if t.grid != grid {
            let op = if t.grid == (0, 0) { "open" } else { "resize" };
            let _=t.tx.send(json!({"op":op,"id":self.selected,"workspace":workspace,"cols":grid.0,"rows":grid.1}));
            t.grid = grid
        }
        let focus = t.focus.clone();
        let tx = t.tx.clone();
        let scroll = tx.clone();
        let mut screen=div().id("console").relative().flex_1().min_h_0().overflow_hidden().text_size(px(12.5)).line_height(px(16.)).font_family(crate::theme::mono())
            .track_focus(&focus).on_mouse_down(MouseButton::Left,move|_,w,cx|{
                focus.focus(w,cx);
                #[cfg(windows)]
                crate::windows_input::show_keyboard(w);
            })
            .on_scroll(move|e,_,cx|{
                let delta=f32::from(e.delta.pixel_delta(px(16.)).y);
                if delta!=0.{let _=scroll.send(json!({"op":"scroll","lines": -delta.signum()*((delta/16.).abs().round().max(1.))}));}
                cx.stop_propagation()
            })
;
        if t.frame["error"] == true {
            screen = screen.child(theme::label("Terminal unavailable."))
        }
        for line in t.frame["lines"].as_array().into_iter().flatten() {
            screen = screen.child(
                div()
                    .h(px(16.))
                    .whitespace_nowrap()
                    .child(styled_line(line)),
            );
        }
        if let (Some(x), Some(y)) = (t.frame["x"].as_u64(), t.frame["y"].as_u64())
            && t.frame["exited"] != true
            && t.blink
                .visible(t.focus.is_focused(w) && w.is_window_active(), 600, w, cx)
        {
            screen = screen.child(
                div()
                    .absolute()
                    .left(px(x as f32 * 7.53))
                    .top(px(y as f32 * 16.))
                    .w(px(1.))
                    .h(px(16.))
                    .bg(rgb(0xeeeeee)),
            )
        }
        let panel = div();
        #[cfg(feature = "visual-check")]
        let panel = panel.relative().child(visual::measure(&visual::TERMINAL));
        panel
            .w_full()
            .h(px(height))
            .flex_none()
            .flex()
            .flex_col()
            .bg(rgb(0x161616))
            .shadow(vec![BoxShadow {
                color: rgba(if theme::light() {
                    0x00000018
                } else {
                    0x00000073
                })
                .into(),
                offset: point(px(0.), px(-22.)),
                blur_radius: px(44.),
                spread_radius: px(0.),
                inset: false,
            }])
            .border_t_1()
            .border_color(rgb(0x343434))
            .child(
                div()
                    .h(px(36.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .pl(px(12.))
                    .pr(px(8.))
                    .text_size(px(11.))
                    .child(icon!("square-terminal", 14.))
                    .child(theme::label("Terminal"))
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .truncate()
                            .text_color(rgb(0x8a8a8a))
                            .child(workspace),
                    )
                    .child(
                        button("maximize", 28.)
                            .child(if t.full {
                                icon!("minimize-2", 14.)
                            } else {
                                icon!("maximize-2", 14.)
                            })
                            .on_click(cx.listener(|s, _, w, cx| {
                                if let Some(t) = &mut s.terminal {
                                    t.full = !t.full;
                                    t.focus.focus(w, cx);
                                    cx.notify()
                                }
                            })),
                    )
                    .child(
                        button("close-terminal", 28.)
                            .child(icon!("x", 14.))
                            .on_click(cx.listener(|s, _, w, cx| s.toggle_terminal(w, cx))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .pl(px(10.))
                    .pr(px(8.))
                    .pt(px(7.))
                    .pb(px(5.))
                    .child(screen),
            )
            .when(!t.full, |d| {
                d.relative().child(
                    div()
                        .absolute()
                        .top(px(-4.))
                        .h(px(8.))
                        .w_full()
                        .cursor_row_resize()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|s, e: &MouseDownEvent, _, _| {
                                if let Some(t) = &mut s.terminal {
                                    t.drag = Some((t.height, f32::from(e.position.y)))
                                }
                            }),
                        ),
                )
            })
    }
}
