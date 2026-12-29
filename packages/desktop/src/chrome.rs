use super::*;
use std::time::Duration;

pub(super) const DIVIDER_HALF: f32 = 6.;
pub(super) const DIVIDER_LINE: u32 = 0x2a2a2a;

pub(super) fn resize_handle(id: &'static str, t: f32) -> Stateful<Div> {
    let border = theme::color(0x3d3d3d);
    let scale = 0.88 + 0.12 * t;
    div()
        .id(id)
        .absolute()
        .top_0()
        .bottom_0()
        .w(px(DIVIDER_HALF * 2.))
        .flex()
        .items_center()
        .justify_center()
        .occlude()
        .when(t > 0., |d| {
            d.child(
                div()
                    .absolute()
                    .left(px(5.))
                    .w(px(1. + t))
                    .h_full()
                    .bg(theme::tinted(border, 0.72))
                    .opacity(t)
                    .shadow(vec![BoxShadow {
                        color: Rgba {
                            a: 0.1,
                            ..rgb(theme::accent())
                        }
                        .into(),
                        spread_radius: px(3.),
                        offset: Default::default(),
                        blur_radius: px(0.),
                        inset: false,
                    }]),
            )
            .child(
                div()
                    .absolute()
                    .w(px(7. * scale))
                    .h(px(36. * scale))
                    .rounded_full()
                    .border_1()
                    .border_color(theme::tinted(border, 0.42))
                    .bg(theme::tinted(
                        if theme::light() {
                            rgb(0xf2f2f2)
                        } else {
                            rgb(0x212121)
                        },
                        0.12,
                    ))
                    .shadow(vec![BoxShadow {
                        color: rgba(0x00000024).into(),
                        offset: point(px(0.), px(2.)),
                        blur_radius: px(8.),
                        spread_radius: px(0.),
                        inset: false,
                    }])
                    .opacity(t),
            )
        })
        .cursor_col_resize()
}

pub(super) fn assistant_mark(cx: &App) -> Arc<RenderImage> {
    let c = if theme::light() {
        theme::tinted(rgb(0x8296b8), 0.35)
    } else {
        theme::tinted(rgb(0xffffff), 0.23)
    };
    let [r, g, b] = [c.r, c.g, c.b].map(|v| (v * 255.).round() as u8);
    let svg = include_str!("../icons/assistant.svg")
        .replace("currentColor", &format!("#{r:02x}{g:02x}{b:02x}"));
    // The mark must already be available when the first navigation row paints.
    cx.svg_renderer().render_single_frame(svg.as_bytes(), 0.5)
        .expect("bundled assistant mark")
}

#[derive(Default)]
pub(super) struct Interface {
    pub panel: &'static str,
    pub preferences: Value,
    pub config: Value,
    pub project: Value,
    pub meter: Value,
    pub data: Value,
    pub workspace: String,
    pub files: HashMap<String, attachments::Files>,
    pub collapsed: HashSet<String>,
    pub limits: HashMap<(bool, String), usize>,
    pub older_models: bool,
    pub archived: bool,
    pub assistant: String,
    pub failed: bool,
    pub saving: bool,
    pub active: usize,
    pub query: Option<String>,
    pub width: f32,
    pub resizing: Option<f32>,
    pub divider_hover: bool,
    pub divider_motion: motion::Hover,
    pub transition: Option<motion::Transition>,
    pub anchor: Point<Pixels>,
    pub nav_id: String,
    pub reactions: HashMap<String, String>,
    pub quotes: HashMap<String, String>,
}

fn button_base(id: impl Into<ElementId>, size: f32) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(size))
        .rounded(px(7.))
        .cursor_pointer()
        .relative()
}
pub(super) fn button(id: impl Into<ElementId>, size: f32) -> Stateful<Div> {
    button_base(id, size)
        .child(motion::hover_fill(7., 0.075))
        .hover(|s| s.text_color(crate::theme::color(0xe6e6e6)))
        .active(|s| s.bg(crate::theme::color(0x323232)))
}
pub(super) fn update_control(symbol: Option<Svg>, label: String) -> Stateful<Div> {
    let ink = theme::color(0x92b2ee);
    div()
        .id("app-update")
        .ml_auto()
        .flex_none()
        .flex()
        .items_center()
        .h(px(30.))
        .gap(px(4.))
        .whitespace_nowrap()
        .text_size(px(11.))
        .font_weight(FontWeight(510.))
        .text_color(ink)
        .when_some(symbol, |d, icon| d.child(icon.text_color(ink)))
        .child(label)
}

pub(super) fn label(path: &str) -> String {
    std::path::Path::new(path)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(path)
        .to_owned()
}
fn age(t: &Value) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let seconds = now.saturating_sub(t["updatedAt"].as_u64().unwrap_or(0) / 1000);
    match seconds {
        0..60 => theme::tr("Now", "现在").into(),
        60..3600 => format!("{}m", seconds / 60),
        3600..86400 => format!("{}h", seconds / 3600),
        _ => format!("{}d", seconds / 86400),
    }
}
pub(super) const HEADER_HEIGHT: f32 = 48.;
const NAV_ICON: f32 = 18.;
const NAV_CENTER: f32 = 12. + 3. + 10. + NAV_ICON / 2.;
pub(super) const CAPTION_WIDTH: f32 = 3. * 46.;

pub(super) fn integrated_caption(w: &Window) -> bool {
    cfg!(windows) && !w.is_fullscreen()
}

pub(super) fn caption_buttons(w: &Window, preview: bool) -> Div {
    use WindowControlArea::{Close, Max, Min};
    let minimize = br#"<svg xmlns="http://www.w3.org/2000/svg" width="12" height="12" viewBox="0 0 12 12"><path d="M1 5.5h10v1H1z"/></svg>"#;
    let maximize = br#"<svg xmlns="http://www.w3.org/2000/svg" width="12" height="12" viewBox="0 0 12 12"><path fill="none" stroke="black" d="M1.5 1.5h9v9h-9z"/></svg>"#;
    let restore = br#"<svg xmlns="http://www.w3.org/2000/svg" width="12" height="12" viewBox="0 0 12 12"><path fill="none" stroke="black" d="M1.5 3.5h7v7h-7zM3.5 3.5v-2h7v7h-2"/></svg>"#;
    let close = br#"<svg xmlns="http://www.w3.org/2000/svg" width="12" height="12" viewBox="0 0 12 12"><path stroke="black" d="m1 1 10 10M1 11 11 1"/></svg>"#;
    let zoom: &[u8] = if w.is_maximized() { restore } else { maximize };
    let mut group = div().absolute().top_0().right_0().flex().occlude()
        .when(preview, |d| d.bg(rgba(0x00000080)));
    // The platform maps these regions to native non-client hit tests, including
    // HTMAXBUTTON for Snap Layouts. Don't dispatch a second action on click.
    for (id, area, glyph) in [
        ("window-min", Min, minimize.as_slice()),
        ("window-zoom", Max, zoom),
        ("window-close", Close, close.as_slice()),
    ] {
        group = group.child(
            div().id(id).group(id).w(px(CAPTION_WIDTH / 3.)).h(px(HEADER_HEIGHT))
                .flex().items_center().justify_center()
                .text_color(theme::color(0xe8e8e8))
                .window_control_area(area)
                .hover(move |d| if id == "window-close" {
                    d.bg(rgb(0xc42b1c)).text_color(rgb(0xffffff))
                } else {
                    d.bg(theme::color(0x292929))
                })
                .child(svg().data(glyph).size(px(12.)).text_color(if preview { rgb(0xffffff) } else { theme::color(0xe8e8e8) })
                    .when(id == "window-close", |s| s.group_hover(id, |s| s.text_color(rgb(0xffffff))))),
        );
    }
    group
}

fn dragbar() -> Div {
    let bar = div().h(px(HEADER_HEIGHT)).flex_none();
    if cfg!(windows) {
        return bar.window_control_area(WindowControlArea::Drag);
    }
    bar.on_mouse_down(MouseButton::Left, |e, w, _| {
        if e.click_count == 2 {
            w.zoom_window()
        } else {
            w.start_window_move()
        }
    })
}
fn ring(percent: f32) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, w, _| {
            let center = bounds.center();
            #[cfg(feature = "visual-check")]
            visual::METER.set(center);
            for (fraction, col) in [
                (1., if theme::light() { 0xdadada } else { 0x414141 }),
                (percent / 100., theme::accent()),
            ] {
                if fraction <= 0. {
                    continue;
                }
                let mut path = PathBuilder::stroke(px(2.));
                let steps = (fraction * 72.).ceil() as usize;
                for i in 0..=steps {
                    let angle = std::f32::consts::TAU * fraction * i as f32 / steps as f32;
                    let pos = center + point(px(6.5 * angle.sin()), px(-6.5 * angle.cos()));
                    if i == 0 {
                        path.move_to(pos)
                    } else {
                        path.line_to(pos)
                    }
                }
                if let Ok(arc) = path.build() {
                    w.paint_path(arc, rgb(col))
                }
            }
        },
    )
    .size(px(15.))
    .flex_none()
}
fn pair(left: &str, right: String) -> Div {
    div()
        .flex()
        .justify_between()
        .text_size(px(10.))
        .line_height(px(15.))
        .text_color(crate::theme::color(0x858585))
        .child(left.to_owned())
        .child(div().text_color(crate::theme::color(0xbbbbbb)).child(right))
}
fn menu_model(i: usize, m: &Value, selected: bool) -> Stateful<Div> {
    row(("model", i))
        .h(px(34.))
        .px(px(6.))
        .rounded(px(6.))
        .gap(px(6.))
        .child(icon!("cpu", 14.))
        .child(
            div()
                .min_w_0()
                .flex_1()
                .child(
                    div()
                        .truncate()
                        .text_size(px(11.))
                        .line_height(px(13.75))
                        .font_weight(FontWeight(590.))
                        .child(field(m, "label")),
                )
                .child(
                    div()
                        .truncate()
                        .text_size(px(8.5))
                        .mt(px(1.))
                        .line_height(px(10.2))
                        .text_color(crate::theme::color(0x858585))
                        .child(field(m, "name")),
                ),
        )
        .when(selected, |d| {
            d.bg(crate::theme::color(0x303030))
                .child(icon!("check", 13.))
        })
}
fn menu_row(id: &'static str) -> Stateful<Div> {
    base_row(id)
        .h(px(30.))
        .px(px(7.))
        .gap(px(8.))
        .rounded(px(6.))
        .text_size(px(11.5))
        .text_color(crate::theme::color(0xc9c9c9))
        .hover(move |d| {
            if id == "delete" {
                d.bg(rgba(0xcf525c1a))
                    .text_color(crate::theme::color(0xe58085))
            } else {
                d.bg(rgba(if theme::light() {
                    0x0000000d
                } else {
                    0xffffff0e
                }))
            }
        })
}
fn danger_row() -> Stateful<Div> {
    menu_row("delete")
        .text_color(crate::theme::color(0xe58085))
        .child(icon!("trash-2", 14.))
        .child(theme::tr("Delete", "删除"))
}
fn menu_position(anchor: Point<Pixels>, width: f32, height: f32, rows: usize) -> Point<Pixels> {
    let h = 10. + 30. * rows as f32;
    let y = f32::from(anchor.y);
    point(
        px((f32::from(anchor.x) - 8.).min(width - 178.).max(10.)),
        px(if y + 5. + h <= height - 10. {
            y + 5.
        } else {
            (y - 28. - 5. - h).max(10.)
        }),
    )
}
fn menu_button(
    id: &'static str,
    size: f32,
    target: String,
    key: &'static str,
    cx: &Context<Desktop>,
) -> Stateful<Div> {
    let bounds = std::rc::Rc::new(std::cell::Cell::new(Point::default()));
    let trigger = bounds.clone();
    button(id, size)
        .relative()
        .child(
            canvas(
                move |b, _, _| {
                    #[cfg(feature = "visual-check")]
                    if id == "task-options" {
                        visual::TASK.set(b)
                    }
                    bounds.set(b.bottom_left())
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0()
            .size_full(),
        )
        .child(icon!("ellipsis", 15.))
        .on_click(cx.listener(move |s, _, _, cx| {
            cx.stop_propagation();
            s.ui.anchor = trigger.get();
            s.ui.nav_id = target.clone();
            s.panel(key, cx)
        }))
}
fn popup() -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(5.))
        .p(px(12.))
        .bg(rgba(if theme::light() {
            0xfafafaf7
        } else {
            0x191919f5
        }))
        .border_1()
        .border_color(rgba(if theme::light() {
            0x0000001f
        } else {
            0xffffff1f
        }))
        .rounded(px(13.))
        .shadow(vec![
            BoxShadow {
                color: rgba(if theme::light() {
                    0x2323232e
                } else {
                    0x00000075
                })
                .into(),
                offset: point(px(0.), px(18.)),
                blur_radius: px(54.),
                spread_radius: px(0.),
                inset: false,
            },
            BoxShadow {
                color: rgba(0xffffff06).into(),
                offset: point(px(0.), px(1.)),
                blur_radius: px(0.),
                spread_radius: px(0.),
                inset: true,
            },
        ])
        .text_color(crate::theme::color(0xc9c9c9))
}
fn usage_panel(m: &Value) -> Div {
    let mut panel = popup()
        .when(theme::light(), |d| {
            d.shadow(vec![BoxShadow {
                color: rgba(0x23232316).into(),
                offset: point(px(0.), px(5.)),
                blur_radius: px(20.),
                spread_radius: px(0.),
                inset: false,
            }])
        })
        .w(px(296.))
        .gap(px(0.))
        .child(
            div()
                .flex()
                .justify_between()
                .h(px(27.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(12.))
                .child(theme::label("Context"))
                .child(
                    div()
                        .text_size(px(9.))
                        .font_weight(FontWeight::NORMAL)
                        .text_color(crate::theme::color(0x888888))
                        .child(if m["exact"] == true {
                            "Total exact"
                        } else {
                            "Estimated"
                        }),
                ),
        )
        .child(
            div()
                .flex()
                .items_baseline()
                .gap(px(5.))
                .h(px(24.))
                .text_size(px(20.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(crate::theme::color(0xececec))
                .child(field(m, "used"))
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(crate::theme::color(0x838383))
                        .child(format!("/ {} tokens", field(m, "budget"))),
                ),
        )
        .child(
            div()
                .mt(px(10.))
                .mb(px(11.))
                .h(px(5.))
                .bg(crate::theme::color(0x383838))
                .rounded_full()
                .child(
                    div()
                        .h_full()
                        .rounded_full()
                        .bg(crate::theme::color(0x91a5ec))
                        .w(relative(m["percent"].as_f64().unwrap_or(0.) as f32 / 100.)),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(5.))
                .child(pair("Used", format!("{} tokens", field(m, "used"))))
                .child(pair(
                    "Available",
                    format!("{} tokens left", field(m, "remaining")),
                ))
                .child(pair(
                    "Output limit",
                    format!("{} tokens", field(m, "output")),
                ))
                .child(pair(
                    "Model window",
                    format!("{} tokens", field(m, "window")),
                )),
        )
        .child(
            div()
                .mt(px(12.))
                .border_t_1()
                .border_color(crate::theme::color(0x333333))
                .pt(px(11.))
                .mb(px(1.))
                .child(pair(
                    "Breakdown",
                    if m["pending"] == true {
                        "Pending".into()
                    } else {
                        "Estimated".into()
                    },
                )),
        );
    for (i, r) in m["rows"].as_array().into_iter().flatten().enumerate() {
        panel = panel.child(
            div()
                .flex()
                .items_center()
                .mt(px(7.))
                .gap(px(7.))
                .child(
                    div()
                        .size(px(6.))
                        .rounded_full()
                        .bg(rgb([0x8fa6ec, 0x90c4ac, 0xdbb879, 0xbd9fe6][i % 4])),
                )
                .child(
                    pair(
                        r[0].as_str().unwrap_or_default(),
                        r[1].as_str().unwrap_or_default().to_owned(),
                    )
                    .flex_1(),
                ),
        )
    }
    panel
}

impl Desktop {
    pub fn current(&self) -> Option<&Value> {
        self.tasks.iter().find(|t| t["id"] == self.selected)
    }
    pub fn personal(&self) -> bool {
        !self.selected.is_empty()
            && (self.selected == self.ui.assistant
                || self.current().is_some_and(|t| t["purpose"] == "assistant"))
    }
    fn mark(&self, size: f32) -> impl IntoElement {
        img(self.mark.clone()).size(px(size)).flex_none()
    }
    pub fn close_panel(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.preview = None;
        self.release_page();
        self.ui.panel = "";
        if self.searching {
            self.request("end-search");
            self.ui.data = Value::Null;
        }
        self.searching = false;
        self.drafts[&self.selected].focus_handle(cx).focus(w, cx);
        let handle = cx.weak_entity();
        w.on_next_frame(move |w, cx| {
            if let Some(view) = handle.upgrade() {
                let state = view.read(cx);
                if state.ui.panel.is_empty() {
                    state.drafts[&state.selected].focus_handle(cx).focus(w, cx)
                }
            }
        });
        cx.notify()
    }
    pub fn start_edit(
        &mut self,
        key: &'static str,
        id: String,
        text: String,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.ui.nav_id = id;
        self.ui.panel = key;
        self.ui.failed = false;
        self.ui.saving = false;
        self.edit.update(cx, |v, cx| {
            v.rename_mode(key == "rename");
            v.set_content(text, w, cx)
        });
        self.edit.focus_handle(cx).focus(w, cx);
        cx.notify()
    }
    pub fn save_edit(&mut self, remove: bool, cx: &mut Context<Self>) {
        let text = self.edit.read(cx).content.to_string();
        if self.ui.saving || (!remove && text.trim().is_empty()) {
            return;
        }
        self.ui.saving = true;
        self.ui.failed = false;
        let _ = self
            .tx
            .send(json!({"op":self.ui.panel,"target":self.ui.nav_id,"text":text,"remove":remove}));
        cx.notify()
    }
    pub fn panel(&mut self, key: &'static str, cx: &mut Context<Self>) {
        self.release_page();
        self.ui.panel = if self.ui.panel == key { "" } else { key };
        self.ui.data = Value::Null;
        self.ui.failed = false;
        self.ui.saving = false;
        match self.ui.panel {
            "background" => {
                self.request(key);
                if self.has_rail() {
                    self.request("review")
                }
            }
            #[cfg(target_os = "macos")]
            "browser-preview" => {if !self.preview_presented && !plugin_host::has_page(&self.selected){self.request(key)}}
            #[cfg(not(target_os = "macos"))]
            "browser-preview" => self.request(key),
            "review" | "browse" => self.open_workbench(cx),
            "skills" | "overview" => self.request(key),
            "schedules" | "devices" | "pair" => self.panel_request(json!({"op":key}), cx),
            "models" => {
                self.ui.older_models = false;
                self.request("model")
            }
            _ => {}
        }
        cx.notify()
    }
    fn picker(&self, files: bool, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files,
            directories: !files,
            multiple: files,
            prompt: None,
        });
        let id = self.selected.clone();
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = paths.await {
                let _ = this.update(cx, |s, cx| {
                    if files {
                        s.attach(
                            id,
                            paths.into_iter().map(attachments::Source::Path).collect(),
                            cx,
                        );
                    } else if let Some(path) = paths
                        .into_iter()
                        .find_map(|p| p.into_os_string().into_string().ok())
                    {
                        s.ui.workspace = path
                    }
                    cx.notify()
                });
            }
        })
        .detach()
    }
    fn toggle(&self, cx: &Context<Self>) -> impl IntoElement {
        button("sidebar-toggle", 28.).occlude()
            .child(
                if self.sidebar {
                    icon!("panel-left-close", 16.)
                } else {
                    icon!("panel-left-open", 16.)
                }
                .text_color(crate::theme::color(0x7b7b7b)),
            )
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|s, _, w, cx| s.toggle_sidebar(w, cx)))
    }
    pub fn header(&self, w: &Window, cx: &Context<Self>, workbench_open: bool) -> Div {
        // Only a separate workbench can host the caption above its own panel.
        let reserve = if integrated_caption(w) && !workbench_open {
            CAPTION_WIDTH + 8.
        } else {
            22.
        };
        let mut head = div()
            .w_full()
            .relative()
            .flex()
            .items_center()
            .flex_none()
            .h(px(HEADER_HEIGHT))
            .pr(px(reserve))
            .when(!self.personal() && !self.selected.is_empty(), |d| {
                d.border_b_1().border_color(crate::theme::color(0x282828))
            })
            .when(self.personal(), |d| d.child(motion::header_fade()))
            .child(dragbar().absolute().inset_0())
            .when(!self.sidebar, |d| {
                d.pl(px(if !cfg!(target_os = "macos") || w.is_fullscreen() { 60. } else { 130. })).child(
                    div()
                        .absolute()
                        .left(px(if !cfg!(target_os = "macos") || w.is_fullscreen() { NAV_CENTER - 14. } else { 84. }))
                        .top(px(10.))
                        .child(self.toggle(cx)),
                )
            });
        if self.personal() {
            head = head.child(
                div()
                    .absolute()
                    .left(relative(0.5))
                    .ml(px(-40.))
                    .top(px(5.))
                    .w(px(80.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(3.))
                    .child(self.mark(30.))
                    .child(
                        div()
                            .h(px(20.))
                            .rounded_full()
                            .px(px(9.))
                            .flex()
                            .items_center()
                            .gap(px(5.))
                            .text_size(px(10.))
                            .child(
                                div()
                                    .size(px(5.))
                                    .rounded_full()
                                    .bg(crate::theme::color(0x76ad91)),
                            )
                            .child("Shun"),
                    ),
            );
        } else if let Some(t) = self.current() {
            head = head
                .child(
                    div()
                        .ml(px(22.))
                        .min_w_0()
                        .truncate()
                        .text_size(px(13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(field(t, "title")),
                )
                .child(menu_button(
                    "task-options",
                    28.,
                    self.selected.clone(),
                    "task",
                    cx,
                ).occlude());
        }
        let personal = self.personal();
        head.child(
            div()
                .occlude()
                .ml_auto()
                .when(integrated_caption(w), |d| d.h(px(HEADER_HEIGHT)).items_center().self_start())
                .flex()
                .gap(px(2.))
                .when(!personal && self.ui.project["head"].is_string(), |d| {
                    d.child(self.branch_button(cx))
                })
                .when(!personal && self.ui.project["preview"] == true, |d| {
                    d.child(
                        button("preview-trigger", 30.)
                            .when(self.ui.panel == "browser-preview", |b| {
                                b.bg(crate::theme::color(0x292929))
                            })
                            .child(icon!("monitor", 16.))
                            .on_click(cx.listener(|s, _, _, cx| s.panel("browser-preview", cx))),
                    )
                })
                .when(!personal && self.ui.project["terminal"] == true, |d| {
                    d.child(
                        button("terminal-trigger", 30.)
                            .when(self.terminal.is_some(), |b| {
                                b.bg(crate::theme::color(0x292929))
                            })
                            .child(icon!("square-terminal", 16.))
                            .on_click(cx.listener(|s, _, w, cx| s.toggle_terminal(w, cx))),
                    )
                })
                .child(
                    button("environment", if personal { 34. } else { 30. })
                        .when(self.ui.panel == "background", |b| {
                            b.bg(theme::color(0x292929))
                        })
                        .child(
                            if personal {
                                icon!("notebook-text", 17.)
                            } else {
                                icon!("sliders-horizontal", 16.)
                            }
                            .text_color(theme::color(
                                if self.ui.panel == "background" {
                                    0xeeeeee
                                } else {
                                    0x929292
                                },
                            )),
                        )
                        .on_click(cx.listener(move |s, _, _, cx| {
                            s.panel(if personal { "overview" } else { "background" }, cx)
                        })),
                ),
        )
    }
    pub fn show_archive(&mut self, archived: bool, w: &mut Window, cx: &mut Context<Self>) {
        self.ui.archived = archived;
        let _ = self.tx.send(json!({"op":"list","enabled":archived}));
        self.close_panel(w, cx);
    }

    pub fn sidebar_view(&self, w: &Window, cx: &Context<Self>) -> Div {
        let mut side = div()
            .flex()
            .flex_col()
            .font_weight(FontWeight(450.))
            .w(px(self.ui.width))
            .flex_none()
            .bg(crate::theme::color(0x191919))
            .border_r_1()
            .border_color(if theme::light() { rgb(0xededed) } else { theme::color(DIVIDER_LINE) })
            .px(px(12.))
            .pb(px(12.))
            .child(
                dragbar()
                    .flex()
                    .items_center()
                    .pl(px(if !cfg!(target_os = "macos") || w.is_fullscreen() { NAV_CENTER - 12. - 14. } else { 72. }))
                    .child(self.toggle(cx)),
            )
            .child(
                div()
                    .mx(px(3.))
                    .mt(px(7.))
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        row("assistant")
                            .when(self.personal(), |d| d.bg(crate::theme::color(0x2c2c2c)))
                            .child(self.mark(NAV_ICON))
                            .child("Shun")
                            .on_click(cx.listener(|s, _, w, cx| {
                                if let Some(t) = s.tasks.iter().find(|t| {
                                    t["purpose"] == "assistant" && t["archivedAt"].is_null()
                                }) {
                                    s.select(field(t, "id"), w, cx)
                                } else {
                                    s.request("assistant")
                                }
                            })),
                    )
                    .child(
                        row("new")
                            .child(icon!("plus", NAV_ICON))
                            .child(theme::tr("New task", "新建任务"))
                            .child(
                                div()
                                    .ml_auto()
                                    .flex_none()
                                    .whitespace_nowrap()
                                    .text_right()
                                    .text_size(px(11.))
                                    .text_color(crate::theme::color(0x737373))
                                    .child(if cfg!(target_os = "macos") {
                                        "⌘N"
                                    } else {
                                        "Ctrl+N"
                                    }),
                            )
                            .on_click(cx.listener(|s, _, w, cx| s.select(String::new(), w, cx))),
                    )
                    .child(
                        row("search")
                            .child(icon!("search", NAV_ICON))
                            .child(theme::tr("Search", "搜索"))
                            .child(
                                div()
                                    .ml_auto()
                                    .flex_none()
                                    .whitespace_nowrap()
                                    .text_size(px(11.))
                                    .text_color(theme::color(0x737373))
                                    .child(if cfg!(target_os = "macos") {
                                        "⌘K"
                                    } else {
                                        "Ctrl+K"
                                    }),
                            )
                            .on_click(cx.listener(|s, _, w, cx| s.search(w, cx))),
                    )
                    .when(self.ui.archived, |nav| {
                        nav.child(
                            row("back-to-tasks")
                                .child(icon!("arrow-left", NAV_ICON))
                                .child(theme::tr("Back to tasks", "返回任务列表"))
                                .on_click(cx.listener(|s, _, w, cx| s.show_archive(false, w, cx))),
                        )
                    }),
            );
        let mut tree = div()
            .id("tree")
            .flex_1()
            .min_h_0()
            .mt(px(16.))
            .mb(px(6.))
            .px(px(3.))
            .overflow_y_scroll();
        let mut groups: Vec<(&str, Vec<&Value>)> = vec![];
        for t in &self.tasks {
            if !t["purpose"].is_null() || t["archivedAt"].is_number() != self.ui.archived {
                continue;
            }
            let path = t["workspace"].as_str().unwrap_or_default();
            if let Some((_, items)) = groups.last_mut().filter(|(p, _)| *p == path) {
                items.push(t)
            } else {
                groups.push((path, vec![t]))
            }
        }

        if groups.is_empty() {
            tree = tree.child(
                div()
                    .px(px(10.))
                    .pt(px(14.))
                    .text_size(px(12.))
                    .text_color(crate::theme::color(0x727272))
                    .child(if self.online {
                        "No tasks yet"
                    } else {
                        "Waiting for Shun…"
                    }),
            )
        }
        for (i, (path, tasks)) in groups.into_iter().enumerate() {
            let key = (self.ui.archived, path.to_owned());
            let collapsed = self.ui.collapsed.contains(path);
            let page = tasks[0]["pageSize"].as_u64().unwrap_or(5) as usize;
            let limit = self.ui.limits.get(&key).copied().unwrap_or(page);
            if path.is_empty() {
                tree = tree.child(
                    div()
                        .mt(px(13.))
                        .mb(px(1.))
                        .pl(px(9.))
                        .h(px(20.))
                        .text_size(px(10.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(crate::theme::color(0x6b6b6b))
                        .child(theme::label(if self.ui.archived {
                            "ARCHIVED TASKS"
                        } else {
                            "RECENTS"
                        })),
                )
            } else {
                let folder = path.to_owned();
                let create = path.to_owned();
                let context = create.clone();
                tree = tree.child(
                    row(("group", i))
                        .group("folder")
                        .mt(px(8.))
                        .h(px(30.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::color(0xcbcbcb))
                        .text_size(px(13.))
                        .child(div().w(px(NAV_ICON)).flex_none().flex().justify_center().child(if collapsed {
                            icon!("chevron-right", 16.)
                        } else {
                            icon!("folder-open", 16.)
                        }))
                        .child(div().flex_1().min_w_0().truncate().child(label(path)))
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |s, e: &MouseDownEvent, _, cx| {
                                cx.stop_propagation();
                                s.ui.anchor = e.position;
                                s.ui.nav_id = context.clone();
                                s.panel("project-actions", cx)
                            }),
                        )
                        .child(
                            menu_button("folder-menu", 22., path.to_owned(), "project-actions", cx)
                                .opacity(0.)
                                .group_hover("folder", |d| d.opacity(1.)),
                        )
                        .when(!self.ui.archived, |d| {
                            d.child(
                                button("add-in-folder", 22.)
                                    .opacity(0.)
                                    .group_hover("folder", |d| d.opacity(1.))
                                    .child(icon!("plus", 14.))
                                    .on_click(cx.listener(move |s, _, w, cx| {
                                        cx.stop_propagation();
                                        s.ui.workspace = create.clone();
                                        s.select(String::new(), w, cx)
                                    })),
                            )
                        })
                        .on_click(cx.listener(move |s, _, _, cx| {
                            if !s.ui.collapsed.remove(&folder) {
                                s.ui.collapsed.insert(folder.clone());
                            }
                            cx.notify()
                        })),
                );
                if collapsed {
                    continue;
                }
            }
            for task in tasks.iter().take(limit) {
                let id = field(task, "id");
                let menu = id.clone();
                let selected = id == self.selected;
                tree = tree.child(
                    row(SharedString::from(id.clone()))
                        .group("task")
                        .w_full()
                        .px(px(9.))
                        .gap(px(2.))
                        .text_color(crate::theme::color(0xcbcbcb))
                        .when(!path.is_empty(), |d| d.pl(px(10. + NAV_ICON + 11.)))
                        .when(selected, |d| d.bg(crate::theme::color(0x2c2c2c)))
                        .child(
                            div()
                                .min_w_0()
                                .flex_1()
                                .truncate()
                                .child(field(task, "title")),
                        )
                        .child(
                            div()
                                .relative()
                                .flex_none()
                                .w(px(30.))
                                .h(px(24.))
                                .flex()
                                .items_center()
                                .justify_end()
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(crate::theme::color(0x777777))
                                        .group_hover("task", |d| d.opacity(0.))
                                        .when_else(task["activeRun"].is_string() || (selected && self.running),
                                            |d| d.child(icon!("loader-circle", 13.)
                                                .text_color(crate::theme::color(0x999999))
                                                .with_animation("task-spinner",
                                                    Animation::new(std::time::Duration::from_millis(800)).repeat(),
                                                    |svg, t| svg.with_transformation(Transformation::rotate(percentage(t)))
                                                )),
                                            |d| d.child(age(task)),
                                        ),
                                )
                                .child(
                                    menu_button("task-menu", 24., menu, "actions", cx)
                                        .absolute()
                                        .right_0()
                                        .opacity(0.)
                                        .group_hover("task", |d| d.opacity(1.)),
                                ),
                        )
                        .on_click(cx.listener(move |s, _, w, cx| s.select(id.clone(), w, cx))),
                );
            }
            if tasks.len() > limit {
                tree = tree.child(
                    row(("more", i))
                        .h(px(28.))
                        .text_size(px(10.))
                        .gap(px(7.))
                        .text_color(theme::color(0x828282))
                        .child(icon!("chevron-down", 11.))
                        .child(theme::tr("More", "更多"))
                        .child(div().ml_auto().child(format!("+{}", tasks.len() - limit)))
                        .on_click(cx.listener(move |s, _, _, cx| {
                            s.ui.limits.insert(key.clone(), limit + page);
                            cx.notify()
                        })),
                )
            }
        }
        // Keep the last row fully scrollable above the fixed footer.
        tree = tree.child(div().flex_none().h(px(12.)));
        let footer_button = if self.ui.width < 244. { 28. } else { 32. };
        let mut foot = div()
            .pl(px(NAV_CENTER - 12. - footer_button / 2.))
            .h(px(41.))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(2.))
            .pt(px(8.))
            .border_t_1()
            .border_color(crate::theme::color(0x292929));
        for (key, icon) in [
            ("plugins", icon!("blocks", 16.)),
            ("device-menu", icon!("monitor", 16.)),
            ("settings", icon!("settings", 16.)),
            ("more", icon!("ellipsis", 16.)),
        ] {
            foot = foot.child(button(key, 32.).w(px(footer_button)).child(icon).on_click(cx.listener(
                move |s, _, w, cx| {
                    if matches!(key, "plugins" | "settings") {
                        s.show_page(key, w, cx)
                    } else {
                        s.panel(key, cx)
                    }
                },
            )));
        }
        let version = div()
            .ml_auto()
            .text_size(px(10.))
            .text_color(crate::theme::color(0x929292))
            .child(concat!("v", env!("SHUN_BUNDLE_VERSION")))
            .into_any_element();
        let version = self
            .updater
            .control(cx)
            .map(|v| v.into_any_element())
            .unwrap_or(version);
        side = side.child(tree).child(foot.child(version));
        side
    }

    pub fn divider(&mut self, w: &mut Window, cx: &Context<Self>) -> impl IntoElement {
        let active = self.ui.divider_hover || self.ui.resizing.is_some();
        let t = self.ui.divider_motion.sample(active, w);
        resize_handle("sidebar-resize", t)
            .left(px(self.ui.width - DIVIDER_HALF))
            .on_hover(cx.listener(|s, hover: &bool, _, cx| {
                s.ui.divider_hover = *hover;
                cx.notify()
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, e: &MouseDownEvent, w, cx| {
                    if e.click_count == 2 {
                        s.ui.width = motion::default_width(w);
                        motion::save_width(s.ui.width)
                    } else {
                        s.ui.resizing = Some(s.ui.width - f32::from(e.position.x))
                    }
                    cx.notify()
                }),
            )
    }
    pub fn composer_view(&self, w: &mut Window, cx: &Context<Self>) -> Div {
        let input = self.drafts[&self.selected].clone();
        let files = self.ui.files.get(&self.selected);
        let enabled = self.online
            && (!input.read(cx).content.trim().is_empty()
                || files.is_some_and(|f| !f.items.is_empty()))
            && files.is_none_or(|f| f.loading == 0)
            && !self.pending.contains(&self.selected);
        let model = self.model.clone();
        let m = if self.ui.meter.is_object() {
            &self.ui.meter
        } else {
            &self.ui.config["meter"]
        };
        let mut dock = div().w_full().flex_none().flex().flex_col();
        if self.selected.is_empty() {
            let mut project = div()
                .ml(px(5.))
                .h(px(32.))
                .flex()
                .items_center()
                .mb(px(3.))
                .child(
                    button("project", 28.)
                        .w_auto()
                        .px(px(9.))
                        .gap(px(7.))
                        .text_size(px(12.))
                        .text_color(theme::color(0xababab))
                        .child(icon!("folder-open", 14.))
                        .child(if self.ui.workspace.is_empty() {
                            "Choose project".into()
                        } else {
                            label(&self.ui.workspace)
                        })
                        .child(icon!("chevron-down", 11.))
                        .on_click(cx.listener(|s, _, w, cx| {
                            s.panel("projects", cx);
                            s.project_filter.update(cx, |v, cx| v.reset(w, cx));
                            s.project_filter.focus_handle(cx).focus(w, cx)
                        })),
                );
            if !self.ui.workspace.is_empty() {
                project = project.child(button("detach", 22.).child(icon!("x", 13.)).on_click(
                    cx.listener(|s, _, _, cx| {
                        s.ui.workspace.clear();
                        cx.notify()
                    }),
                ))
            }
            dock = dock.child(div().flex().child(project));
        }
        let mut shadow = theme::color(0x141414);
        shadow.a = 0.72;
        let mut composer = div()
            .shadow(vec![BoxShadow {
                color: if theme::light() {
                    rgba(0x0000000e).into()
                } else {
                    shadow.into()
                },
                offset: point(px(0.), px(4.)),
                blur_radius: px(18.),
                spread_radius: px(0.),
                inset: false,
            }])
            .w_full()
            .flex()
            .flex_col()
            .bg(if theme::light() { rgb(0xffffff) } else { rgb(0x202020) })
            .border_1()
            .border_color(theme::color(0x313131))
            .rounded(px(16.));
        if let Some(quote) = self.ui.quotes.get(&self.selected) {
            let strip = div().relative();
            #[cfg(feature = "visual-check")]
            let strip = strip.child(visual::measure(&visual::QUOTE));
            composer = composer.child(
                strip
                    .flex()
                    .items_center()
                    .mx(px(14.))
                    .mt(px(10.))
                    .gap(px(8.))
                    .text_size(px(12.))
                    .text_color(theme::color(0xababab))
                    .child(icon!("message-circle", 13.))
                    .child(div().min_w_0().max_w(px(168.)).truncate().child(format!(
                        "“{}”",
                        quote.split_whitespace().collect::<Vec<_>>().join(" ")
                    )))
                    .child(button("cancel-quote", 22.).child(icon!("x", 13.)).on_click(
                        cx.listener(|s, _, w, cx| {
                            s.ui.quotes.remove(&s.selected);
                            Self::refresh_visible_change(w, cx);
                            s.drafts[&s.selected].update(cx, |input, cx| input.replying(false, cx));
                            cx.notify()
                        }),
                    )),
            );
        }
        if let Some(skill) = self.palette.selected.get(&self.selected) {
            composer = composer.child(
                div().flex().child(
                    row("selected-skill")
                        .child(icon!("puzzle", 15.))
                        .child(field(skill, "name"))
                        .child(icon!("x", 12.))
                        .on_click(cx.listener(|s, _, _, cx| {
                            s.palette.selected.remove(&s.selected);
                            cx.notify()
                        })),
                ),
            )
        }
        if let Some(files) =
            files.filter(|f| !f.items.is_empty() || f.warning.is_some() || f.loading > 0)
        {
            composer = composer.child(self.file_strip(files, w, cx))
        }
        let chat = self.personal();
        let editor = div()
            .text_color(theme::color(0xeeeeee))
            .overflow_hidden()
            .cursor_text()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, _, w, cx| {
                    s.drafts[&s.selected].focus_handle(cx).focus(w, cx);
                    #[cfg(windows)]
                    crate::windows_input::show_keyboard(w);
                }),
            )
            .child(input);
        let mut bar = div()
            .flex()
            .px(px(8.))
            .gap(px(5.))
            .text_size(px(12.))
            .text_color(crate::theme::color(0x929292))
            .child(
                button("attach", 30.)
                    .child(if chat {
                        icon!("plus", 19.)
                    } else {
                        icon!("paperclip", 15.)
                    })
                    .on_click(cx.listener(|s, e: &ClickEvent, _, cx| {
                        if s.personal() {
                            s.ui.anchor = e.position();
                            s.panel("chat-add", cx)
                        } else {
                            s.picker(true, cx)
                        }
                    })),
            );
        if chat && self.ui.quotes.contains_key(&self.selected) {
            composer = composer
                .rounded(px(18.))
                .child(editor.px(px(14.)).py(px(7.)).min_h(px(40.)));
            bar = bar.items_center().pb(px(8.)).child(div().flex_1());
        } else if chat {
            composer = composer.rounded(px(23.));
            bar = bar
                .items_end()
                .py(px(7.))
                .child(editor.min_w_0().flex_1().py(px(4.5)));
        } else {
            composer = composer.child(
                editor
                    .min_h(px(67.))
                    .pb(px(8.))
                    .flex_none()
                    .pt(px(14.))
                    .px(px(16.)),
            );
            bar = bar
                .h(px(38.))
                .pb(px(8.))
                .items_center()
                .child(div().flex_1());
        }
        if !self.personal() && m.is_object() {
            let percent = m["percent"].as_f64().unwrap_or_default() as f32;
            bar = bar.child(
                button_base("context", 28.)
                    .when(self.ui.panel != "context", |d| {
                        d.child(motion::hover_fill(
                            7.,
                            if theme::light() { 0.035 } else { 0.075 },
                        ))
                    })
                    .active(|d| d.bg(rgb(if theme::light() { 0xededed } else { 0x323232 })))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .w_auto()
                    .px(px(6.))
                    .gap(px(6.))
                    .when(self.ui.panel == "context", |d| {
                        d.bg(rgb(if theme::light() { 0xf1f1f1 } else { 0x2c2c2c }))
                    })
                    .child(ring(percent))
                    .child(
                        div()
                            .font_family(crate::theme::mono())
                            .text_size(px(10.))
                            .text_color(crate::theme::color(0x8e8e8e))
                            .child(format!("{} / {}", field(m, "used"), field(m, "budget"))),
                    )
                    .on_click(cx.listener(|s, _, _, cx| s.panel("context", cx)))
                    .when(self.ui.panel == "context", |d| {
                        d.relative().child(
                            deferred(
                                div().absolute().bottom(px(40.)).right(px(-92.)).child(
                                    usage_panel(m)
                                        .id("usage-popover")
                                        .occlude()
                                        .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                            cx.stop_propagation()
                                        })
                                        .on_click(|_, _, cx| cx.stop_propagation())
                                        .with_animation(
                                            "usage-show",
                                            Animation::new(Duration::from_millis(140)),
                                            |d, t| d.opacity(t),
                                        ),
                                ),
                            )
                            .with_priority(3),
                        )
                    }),
            );
        }
        bar = bar
            .when(!chat, |bar| {
                bar.child(
                    button("models", 30.)
                        .w_auto()
                        .max_w(px(240.))
                        .px(px(8.))
                        .gap(px(6.))
                        .child(div().min_w_0().truncate().child(if model.is_empty() {
                            "Set up model".into()
                        } else {
                            model
                        }))
                        .child(icon!("chevron-down", 14.))
                        .on_click(cx.listener(|s, _, _, cx| s.panel("models", cx))),
                )
            })
            .child(
                div()
                    .id("send")
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .w(px(31.))
                    .h(px(30.))
                    .rounded(px(if chat { 16. } else { 9. }))
                    .bg(rgb(if enabled || self.running {
                        if theme::light() { 0x242424 } else { 0xe5e5e5 }
                    } else if theme::light() {
                        0xeeeeee
                    } else {
                        0x343434
                    }))
                    .when(enabled || self.running, |d| {
                        d.cursor_pointer()
                            .active(|s| s.bg(rgb(if theme::light() { 0x444444 } else { 0xcccccc })))
                    })
                    .when_else(
                        self.running && !enabled,
                        |d| {
                            d.child(
                                div()
                                    .size(px(9.))
                                    .rounded(px(1.5))
                                    .bg(rgb(if theme::light() { 0xffffff } else { 0x111111 })),
                            )
                        },
                        |d| {
                            if chat && self.pending.contains(&self.selected) {
                                return d.child(
                                    div().w(px(16.)).h(px(2.)).rounded_full().overflow_hidden()
                                        .bg(theme::color(0x575757))
                                        .child(div().h_full().rounded_full()
                                            .bg(theme::color(0xe0e0e0))
                                            .with_animation("personal-sending",
                                                Animation::new(std::time::Duration::from_millis(520)).repeat(),
                                                |bar, t| bar.w(px(16. * t))
                                            )),
                                );
                            }
                            d.child(icon!("arrow-up", 18.).text_color(rgb(if enabled {
                                if theme::light() { 0xffffff } else { 0x111111 }
                            } else if theme::light() {
                                0x8f8f8f
                            } else {
                                0x949494
                            })))
                        },
                    )
                    .on_click(cx.listener(move |s, _, w, cx| {
                        if s.running && !enabled {
                            s.request("stop")
                        } else {
                            s.send(w, cx)
                        }
                    })),
            );
        #[cfg(feature = "visual-check")]
        let composer = composer.relative().child(visual::measure(&visual::COMPOSE));
        let menu = self.slash_menu(w, cx);
        dock.relative()
            .capture_action(cx.listener(Self::paste_files))
            .on_drop(cx.listener(|s, paths: &ExternalPaths, w, cx| {
                s.attach(
                    s.selected.clone(),
                    paths
                        .paths()
                        .iter()
                        .cloned()
                        .map(attachments::Source::Path)
                        .collect(),
                    cx,
                );
                s.drafts[&s.selected].focus_handle(cx).focus(w, cx);
            }))
            .when(menu.is_some(), |d| {
                d.capture_action(cx.listener(|s, _: &editor::Above, _, cx| {
                    cx.stop_propagation();
                    s.move_slash(-1, cx)
                }))
                .capture_action(cx.listener(|s, _: &editor::Below, _, cx| {
                    cx.stop_propagation();
                    s.move_slash(1, cx)
                }))
                .capture_key_down(cx.listener(|s, e: &KeyDownEvent, w, cx| {
                    if e.keystroke.key == "tab" {
                        cx.stop_propagation();
                        s.accept_slash(w, cx);
                    }
                }))
            })
            .child(composer.child(bar))
            .children(menu)
    }
    pub fn matches(&self) -> &[Value] {
        self.ui.data.as_array().map_or(&[], Vec::as_slice)
    }
    pub fn overlay(&self, w: &Window, cx: &Context<Self>) -> AnyElement {
        let key = self.ui.panel;
        let width = f32::from(w.viewport_size().width);
        let height = f32::from(w.viewport_size().height);
        let side = if self.sidebar { self.ui.width } else { 0. };
        let margin = ((width - self.rail_width() - side - 820.) / 2.).max(20.);
        let mut card = popup().w(px(310.)).max_h(relative(0.8));
        let mut layer = div()
            .id("overlay")
            .track_focus(&self.panel_focus)
            .absolute()
            .inset_0()
            .flex()
            .items_start()
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, _, w, cx| {
                    w.prevent_default();
                    cx.stop_propagation();
                    s.close_panel(w, cx)
                }),
            );
        let mut list = div().id(key).min_h_0().overflow_y_scroll();
        match key {
            "search" => {
                layer = layer
                    .key_context("TaskSearch")
                    .bg(rgba(0x08080880))
                    .justify_center()
                    .pt(px(height * 0.30));
                card = card
                    .w(px(540.))
                    .gap_0()
                    .bg(crate::theme::color(0x181818))
                    .border_color(crate::theme::color(0x3d3d3d))
                    .max_h(px((height * 0.7 - 18.).min(640.)))
                    .rounded(px(16.))
                    .pt_0()
                    .px(px(10.))
                    .pb(px(10.))
                    .max_w(px(width - 36.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .h(px(46.))
                            .flex_none()
                            .gap(px(9.))
                            .px(px(10.))
                            .border_b_1()
                            .border_color(crate::theme::color(0x2b2b2b))
                            .child(icon!("search", 18.).text_color(crate::theme::color(0x929292)))
                            .child(div().flex_1().child(self.search.clone()))
                            .child(
                                div()
                                    .px(px(6.))
                                    .py(px(3.))
                                    .border_1()
                                    .border_color(crate::theme::color(0x2b2b2b))
                                    .rounded(px(5.))
                                    .text_color(crate::theme::color(0x6d6d6d))
                                    .bg(crate::theme::color(0x212121))
                                    .font_family(crate::theme::mono())
                                    .text_size(px(9.))
                                    .line_height(px(9.))
                                    .child("ESC"),
                            ),
                    )
                    .child(
                        div()
                            .pt(px(10.))
                            .pb(px(8.))
                            .px(px(10.))
                            .text_color(crate::theme::color(0x6d6d6d))
                            .line_height(px(15.))
                            .text_size(px(10.))
                            .child(theme::label("TASKS")),
                    );
                for (i, t) in self.matches().iter().enumerate() {
                    let id = field(t, "id");
                    list = list.child(
                        base_row(("result", i))
                            .h(px(42.))
                            .rounded(px(9.))
                            .text_color(crate::theme::color(0xcbcbcb))
                            .hover(|d| {
                                d.bg(crate::theme::color(0x2b2b2b))
                                    .text_color(crate::theme::color(0xeeeeee))
                            })
                            .text_size(px(13.))
                            .when(i == self.ui.active, |d| {
                                d.bg(crate::theme::color(0x2b2b2b))
                                    .text_color(crate::theme::color(0xeeeeee))
                            })
                            .child(icon!("message-circle", 15.))
                            .child(
                                div()
                                    .min_w_0()
                                    .flex_1()
                                    .truncate()
                                    .child(field(t, "title"))
                                    .when(t["excerpt"].is_string(), |d| {
                                        d.child(
                                            div()
                                                .text_size(px(11.))
                                                .truncate()
                                                .child(field(t, "excerpt")),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .max_w(px(115.))
                                    .truncate()
                                    .text_size(px(11.))
                                    .child(label(&field(t, "workspace"))),
                            )
                            .child(div().text_size(px(11.)).child(age(t)))
                            .when(t["excerpt"].is_string(), |d| d.h(px(52.)))
                            .on_hover(cx.listener(move |s, over: &bool, _, cx| {
                                if *over {
                                    s.ui.active = i;
                                    cx.notify()
                                }
                            }))
                            .on_click(cx.listener(move |s, _, w, cx| s.select(id.clone(), w, cx))),
                    );
                }
            }
            "models" => {
                layer = layer
                    .items_end()
                    .justify_end()
                    .pb(px(62.))
                    .pr(px(margin + 48.));
                card = card.w(px(284.)).max_h(px(276.)).p(px(4.)).rounded(px(10.));
                for (i, m) in self.ui.config["models"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .enumerate()
                {
                    if m["older"] == true && !self.ui.older_models {
                        list = list.child(
                            menu_row("older")
                                .child(icon!("clock", 14.))
                                .child(theme::tr("More models", "更多模型"))
                                .on_click(cx.listener(|s, _, _, cx| {
                                    s.ui.older_models = true;
                                    cx.notify()
                                })),
                        );
                        break;
                    }
                    let model = field(m, "model");
                    let provider = field(m, "providerId");
                    list=list.child(menu_model(i,m,model==field(&self.ui.config,"model")).on_click(cx.listener(move|s,_,w,cx|{
                        let _=s.tx.send(json!({"op":"choose","id":&s.selected,"model":model,"providerId":provider}));
                        s.close_panel(w,cx)
                    })));
                }
                list = list.child(
                    menu_row("model-settings")
                        .child(icon!("settings", 14.))
                        .child(theme::tr("Model settings", "模型设置"))
                        .on_click(cx.listener(|s, _, w, cx| s.show_page("settings", w, cx))),
                );
            }
            "projects" => {
                layer = layer.items_end().pb(px(174.)).pl(px(side + margin + 8.));
                card = card.w(px(286.)).max_h(px(330.)).p(px(5.)).gap(px(2.));
                card = card.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .h(px(32.))
                        .px(px(7.))
                        .child(icon!("search", 14.))
                        .child(div().flex_1().child(self.project_filter.clone())),
                );
                let filter = self.project_filter.read(cx).content.trim().to_lowercase();
                list = list.child(
                    menu_row("standalone")
                        .h(px(32.))
                        .child(icon!("message-circle", 14.))
                        .child(
                            div()
                                .flex_1()
                                .child(theme::tr("Standalone task", "独立任务")),
                        )
                        .when(self.ui.workspace.is_empty(), |d| {
                            d.child(icon!("check", 14.))
                        })
                        .on_click(cx.listener(|s, _, w, cx| {
                            s.ui.workspace.clear();
                            s.close_panel(w, cx)
                        })),
                );
                let mut seen = HashSet::new();
                for (i, task) in self.tasks.iter().enumerate() {
                    let path = field(task, "workspace");
                    if path.is_empty()
                        || !task["archivedAt"].is_null()
                        || !seen.insert(path.clone())
                        || !path.to_lowercase().contains(&filter)
                    {
                        continue;
                    }
                    list = list.child(
                        row(("project", i))
                            .px(px(7.))
                            .gap(px(8.))
                            .h(px(32.))
                            .text_size(px(12.))
                            .child(icon!("folder-open", 14.))
                            .child(div().flex_1().min_w_0().truncate().child(label(&path)))
                            .when(self.ui.workspace == path, |d| d.child(icon!("check", 14.)))
                            .on_click(cx.listener(move |s, _, w, cx| {
                                s.ui.workspace = path.clone();
                                s.close_panel(w, cx)
                            })),
                    );
                }
                list = list
                    .child(div().h(px(1.)).my(px(4.)).bg(crate::theme::color(0x363636)))
                    .child(
                        menu_row("folder")
                            .h(px(32.))
                            .child(icon!("plus", 14.))
                            .child(theme::tr("New project", "新建项目"))
                            .on_click(cx.listener(|s, _, w, cx| {
                                s.close_panel(w, cx);
                                s.picker(false, cx)
                            })),
                    );
            }
            "device-menu" | "more" => {
                layer = layer.items_end().pl(px(12.)).pb(px(48.));
                let devices = key == "device-menu";
                card = card
                    .p(px(6.))
                    .w(px(if devices { 178. } else { 148. }))
                    .gap(px(0.));
                for (title, ic, op) in if devices {
                    [
                        ("Connect phone", icon!("smartphone", 17.), "pair"),
                        ("Remote computers", icon!("monitor", 17.), "devices"),
                    ]
                } else {
                    [
                        ("Schedule", icon!("clock", 16.), "schedules"),
                        ("Archived", icon!("archive", 16.), "archive"),
                    ]
                } {
                    card = card.child(
                        row(op)
                            .text_size(px(12.))
                            .h(px(34.))
                            .child(ic)
                            .child(theme::label(title))
                            .on_click(cx.listener(move |s, _, w, cx| {
                                if op == "archive" {
                                    s.show_archive(!s.ui.archived, w, cx)
                                } else {
                                    s.panel(op, cx)
                                }
                            })),
                    )
                }
            }
            "devices" | "pair" => {
                layer = layer.bg(rgba(0x000000a3)).items_center().justify_center();
                card = card
                    .w(px(if key == "pair" { 380. } else { 480. }))
                    .max_w(relative(0.94))
                    .max_h(relative(0.94))
                    .p(px(0.))
                    .gap(px(0.))
                    .rounded(px(20.))
                    .bg(crate::theme::color(0x141414));
                list = list.child(self.device_panel(cx));
            }
            "overview" | "memories" => {
                layer = layer.bg(rgba(0x00000055)).justify_end().p(px(14.))
                    .when(integrated_caption(w), |d| d.pt(px(HEADER_HEIGHT + 6.)));
                card = card
                    .w(px(420.))
                    .h_full()
                    .max_h(relative(1.))
                    .rounded(px(22.))
                    .p(px(20.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(9.))
                            .child(self.mark(32.))
                            .child("Shun")
                            .child(
                                button("close", 28.)
                                    .ml_auto()
                                    .child(icon!("x", 15.))
                                    .on_click(cx.listener(|s, _, w, cx| s.close_panel(w, cx))),
                            ),
                    );
                {
                    let mut tabs = div()
                        .my(px(18.))
                        .flex()
                        .rounded(px(11.))
                        .p(px(3.))
                        .bg(crate::theme::color(0x292929));
                    for (tab, title) in [("overview", "Activity"), ("memories", "Memory")] {
                        tabs = tabs.child(
                            row(tab)
                                .flex_1()
                                .justify_center()
                                .text_size(px(12.))
                                .when(key == tab, |d| d.bg(crate::theme::color(0x393939)))
                                .child(theme::label(title))
                                .on_click(cx.listener(move |s, _, _, cx| {
                                    s.ui.panel = tab;
                                    cx.notify()
                                })),
                        )
                    }
                    card = card.child(tabs)
                }
                let data = &self.ui.data;
                if key != "memories" {
                    let mut empty = true;
                    for (i, t) in data["schedules"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .enumerate()
                    {
                        if i == 0 {
                            list = list.child(activity_heading(theme::tr(
                                "Following for you",
                                "正在关注",
                            )));
                            empty = false;
                        }
                        list = list.child(
                            activity_record(("watch", i), t, true)
                                .on_click(cx.listener(|s, _, _, cx| s.panel("schedules", cx))),
                        );
                    }
                    for active in [true, false] {
                        let mut first = true;
                        for (i, t) in data["runs"].as_array().into_iter().flatten().enumerate() {
                            if (t["status"] == "running") != active {
                                continue;
                            }
                            if first {
                                first = false;
                                empty = false;
                                list = list.child(activity_heading(if active {
                                    theme::tr("Ongoing", "正在进行中")
                                } else {
                                    theme::tr("Recent", "最近")
                                }))
                            }
                            let id = field(t, "id");
                            list = list.child(activity_record(("run", i), t, false).on_click(
                                cx.listener(move |s, _, w, cx| s.select(id.clone(), w, cx)),
                            ));
                        }
                    }
                    if empty && data.is_object() {
                        list = list.child(theme::tr(
                            "New activity will appear here.",
                            "有新进展时，会在这里留下记录。",
                        ))
                    }
                } else {
                    for (i, t) in data["memories"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .enumerate()
                    {
                        let id = field(t, "id");
                        let text = field(t, "text");
                        list = list.child(
                            div()
                                .id(("memory", i))
                                .cursor_pointer()
                                .hover(|d| d.bg(crate::theme::color(0x292929)))
                                .p(px(12.))
                                .border_b_1()
                                .border_color(crate::theme::color(0x333333))
                                .text_size(px(13.))
                                .child(text.clone())
                                .on_click(cx.listener(move |s, _, w, cx| {
                                    s.start_edit("edit-memory", id.clone(), text.clone(), w, cx)
                                })),
                        );
                    }
                }
                let memory = key == "memories";
                if let Some(offset) = data[if memory {
                    "nextMemoriesOffset"
                } else {
                    "nextRunsOffset"
                }]
                .as_u64()
                {
                    list = list.child(row("more-items").child(theme::label("Show more")).on_click(
                        cx.listener(move |s, _, _, _| {
                            let _ = s.tx.send(if memory {
                                json!({"op":"overview","memoriesOffset":offset})
                            } else {
                                json!({"op":"overview","runsOffset":offset})
                            });
                        }),
                    ));
                }
            }
            "rename" | "delete" => {
                let deleting = key == "delete";
                let light = theme::light();
                let border = rgb(if light { 0xdddddd } else { 0x3c3c3c });
                let surface = rgb(if light { 0xf3f3f3 } else { 0x292929 });
                layer = layer
                    .bg(rgba(if light { 0x00000040 } else { 0x00000070 }))
                    .items_center()
                    .justify_center();
                card = card
                    .w(px(if deleting { 360. } else { 400. }))
                    .max_w(px(width - 36.))
                    .p(px(if deleting { 18. } else { 17. }))
                    .gap_0()
                    .bg(rgb(if light { 0xffffff } else { 0x1e1e1e }));
                let heading = div()
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme::color(0xefefef));
                if deleting {
                    let title = self
                        .tasks
                        .iter()
                        .find(|t| t["id"] == self.ui.nav_id)
                        .map(|t| field(t, "title"))
                        .unwrap_or_default();
                    let body = theme::tr(
                        "Remove “{}” and its conversation from Shun? Local files are not affected.",
                        "将从 Shun 删除“{}”及其对话记录。本地文件不受影响。",
                    )
                    .replace("{}", &title);
                    card = card
                        .items_center()
                        .child(
                            div()
                                .size(px(32.))
                                .rounded(px(9.))
                                .mb(px(10.))
                                .bg(rgb(if light { 0xfcebed } else { 0x332326 }))
                                .text_color(rgb(if light { 0xb94f59 } else { 0xdd8585 }))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(icon!("trash-2", 16.)),
                        )
                        .child(
                            heading
                                .text_size(px(15.))
                                .child(theme::tr("Delete task?", "删除任务？")),
                        )
                        .child(
                            div()
                                .max_w(px(310.))
                                .mt(px(7.))
                                .mb(px(16.))
                                .text_center()
                                .text_size(px(11.))
                                .line_height(px(16.))
                                .text_color(theme::color(0x929292))
                                .child(body),
                        );
                } else {
                    card = card
                        .child(
                            heading
                                .text_size(px(16.))
                                .mb(px(14.))
                                .child(theme::label("Rename task")),
                        )
                        .child(
                            div()
                                .w_full()
                                .h(px(38.))
                                .px(px(10.))
                                .flex()
                                .flex_col()
                                .justify_center()
                                .rounded(px(8.))
                                .border_1()
                                .border_color(theme::tinted(border, 0.64))
                                .shadow(vec![BoxShadow {
                                    color: Rgba {
                                        a: 0.12,
                                        ..rgb(theme::accent())
                                    }
                                    .into(),
                                    spread_radius: px(3.),
                                    blur_radius: px(0.),
                                    offset: point(px(0.), px(0.)),
                                    inset: false,
                                }])
                                .bg(surface)
                                .overflow_hidden()
                                .child(self.edit.clone()),
                        );
                }
                let action = |id: &'static str| {
                    div()
                        .id(id)
                        .flex()
                        .items_center()
                        .justify_center()
                        .h(px(if deleting { 32. } else { 34. }))
                        .px(px(if deleting { 11. } else { 12. }))
                        .text_size(px(13.))
                        .rounded(px(8.))
                        .cursor_pointer()
                };
                let disabled =
                    self.ui.saving || (!deleting && self.edit.read(cx).content.trim().is_empty());
                let controls = div()
                    .flex()
                    .w_full()
                    .items_center()
                    .gap(px(8.))
                    .when(deleting, |d| d.justify_center())
                    .when(!deleting, |d| d.mt(px(15.)).justify_end())
                    .child(
                        action("cancel")
                            .bg(surface)
                            .border_1()
                            .border_color(border)
                            .hover(move |s| s.bg(rgb(if light { 0xeaeaea } else { 0x323232 })))
                            .child(theme::label("Cancel"))
                            .on_click(cx.listener(|s, _, w, cx| s.close_panel(w, cx))),
                    )
                    .child(
                        action("confirm")
                            .bg(rgb(if deleting { 0xb94f59 } else { theme::accent() }))
                            .text_color(rgb(0xffffff))
                            .child(if deleting {
                                theme::tr("Delete task", "删除任务")
                            } else {
                                theme::label("Save")
                            })
                            .when(disabled, |d| d.opacity(0.45).cursor_default())
                            .when(!disabled, |d| {
                                d.hover(move |s| {
                                    s.bg(if deleting {
                                        rgb(0xa8424c)
                                    } else {
                                        theme::tinted(rgb(0), 0.9)
                                    })
                                })
                                .on_click(cx.listener(move |s, _, _, cx| s.save_edit(deleting, cx)))
                            }),
                    );
                card = card.child(controls);
            }
            "edit-memory" => {
                layer = layer.bg(rgba(0x00000070)).items_center().justify_center();
                card = card
                    .w(px(460.))
                    .p(px(18.))
                    .gap(px(14.))
                    .child(theme::label("Edit memory"));
                {
                    card = card.child(
                        div()
                            .bg(crate::theme::color(0x151515))
                            .rounded_md()
                            .overflow_hidden()
                            .p(px(10.))
                            .child(self.edit.clone()),
                    )
                }
                let mut controls = div().flex().items_center().justify_end();
                if key == "edit-memory" {
                    controls = controls.child(
                        row("forget")
                            .mr_auto()
                            .text_color(crate::theme::color(0xf28484))
                            .child(theme::label("Forget"))
                            .on_click(cx.listener(|s, _, _, cx| s.save_edit(true, cx))),
                    );
                }
                card = card.child(
                    controls
                        .child(
                            row("cancel")
                                .child(theme::label("Cancel"))
                                .on_click(cx.listener(|s, _, w, cx| s.close_panel(w, cx))),
                        )
                        .child(
                            row("confirm")
                                .child(theme::label("Save"))
                                .on_click(cx.listener(move |s, _, _, cx| s.save_edit(false, cx))),
                        ),
                );
            }
            "logs" => {
                layer = layer.justify_end().pt(px(if integrated_caption(w) { HEADER_HEIGHT + 4. } else { 46. })).pr(px(20.));
                card = card.w(px(500.)).child(
                    row("back")
                        .child("‹  Environment")
                        .on_click(cx.listener(|s, _, _, cx| s.panel("background", cx))),
                );
                list = list.font_family(crate::theme::mono()).text_size(px(12.));
                for chunk in self.ui.data["output"].as_array().into_iter().flatten() {
                    list = list.child(field(chunk, "text"))
                }
            }
            "browser-preview" | "review" | "patch" | "browse" => {
                layer = layer
                    .justify_end()
                    .pt(px(if integrated_caption(w) { HEADER_HEIGHT + 4. } else { 46. }))
                    .pr(px(self.rail_width() + 12.));
                card = card
                    .w(px((width - self.rail_width() - 24.)
                        .min(if key == "patch" { 740. } else { 440. })));
                list = list.child(self.workspace_content(key, cx));
            }
            "background" => {
                layer = layer
                    .justify_end()
                    .pt(px(if integrated_caption(w) { HEADER_HEIGHT + 4. } else { 46. }))
                    .pr(px(22. + self.rail_width()));
                card = card
                    .w(px(360.))
                    .p_0()
                    .gap_0()
                    .rounded(px(14.))
                    .bg(theme::color(0x191919))
                    .border_color(theme::color(0x3d3d3d))
                    .shadow(vec![BoxShadow {
                        color: rgba(if theme::light() {
                            0x00000024
                        } else {
                            0x000000cc
                        })
                        .into(),
                        offset: point(px(0.), px(18.)),
                        blur_radius: px(60.),
                        spread_radius: px(0.),
                        inset: false,
                    }])
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .h(px(40.))
                            .flex_none()
                            .px(px(16.))
                            .text_size(px(12.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme::color(0x929292))
                            .child(theme::label("Environment")),
                    );
                list = list
                    .px(px(7.))
                    .pt(px(2.))
                    .pb(px(7.))
                    .child(self.environment_rows(cx));
                for (i, t) in self.ui.data.as_array().into_iter().flatten().enumerate() {
                    if !matches!(
                        t["state"].as_str(),
                        Some("starting" | "running" | "stopping")
                    ) {
                        continue;
                    }
                    let mut process = div()
                        .p(px(9.))
                        .child(field(t, "command"))
                        .child(pair("Status", field(t, "state")));
                    for endpoint in t["endpoints"].as_array().into_iter().flatten() {
                        if let Some(url) = endpoint.as_str().or_else(|| endpoint["url"].as_str()) {
                            process = process.child(url.to_owned())
                        }
                    }
                    let mut controls = div().flex();
                    for (op, title) in [("logs", "Logs"), ("stop-process", "Stop")] {
                        let id = field(t, "sessionId");
                        let target = field(t, "id");
                        controls =
                            controls.child(row((op, i)).child(theme::label(title)).on_click(
                                cx.listener(move |s, _, _, cx| {
                                    if op == "logs" {
                                        s.ui.nav_id = target.clone();
                                        s.panel("logs", cx)
                                    }
                                    let _ = s.tx.send(json!({"op":op,"id":id,"target":target}));
                                }),
                            ));
                    }
                    list = list.child(process.child(controls));
                }
            }
            "project-delete" => {
                layer = layer.bg(rgba(0x00000070)).items_center().justify_center();
                if let Some(ids) = self.ui.data.as_array() {
                    let n = ids.len();
                    card=card.w(px(410.)).p(px(20.)).gap(px(12.)).child(format!("Delete {} from Shun?",label(&self.ui.nav_id)))
                    .child(div().text_size(px(12.)).child(format!("Deletes {n} task records, attachments, and cached data. Project files are not affected.")))
                    .child(div().flex().justify_end().child(menu_row("cancel").child(theme::label("Cancel")).on_click(cx.listener(|s,_,w,cx|s.close_panel(w,cx))))
                    .child(menu_row("confirm").text_color(crate::theme::color(0xe58085)).child(theme::label("Delete project records")).on_click(cx.listener(move |s,_,_,cx|s.panel_request(json!({"op":"project-delete","target":s.ui.nav_id,"confirmed":s.ui.data}),cx)))));
                } else if self.ui.saving {
                    card = card.child(theme::label("Checking project…"));
                }
            }
            "message-actions" | "chat-add" => {
                let mut pos = menu_position(
                    self.ui.anchor,
                    width,
                    height,
                    if key == "chat-add" { 2 } else { 4 },
                );
                if key == "message-actions" {
                    pos.x = pos.x.min(px((width - 274.).max(6.)));
                }
                layer = layer.pt(pos.y).pl(pos.x);
                card = card.w(px(168.)).rounded(px(9.)).p(px(4.)).gap_0();
                if key == "chat-add" {
                    card = card
                        .child(
                            menu_row("add-file")
                                .child(icon!("paperclip", 14.))
                                .child(theme::tr("Attach files", "添加文件"))
                                .on_click(cx.listener(|s, _, w, cx| {
                                    s.close_panel(w, cx);
                                    s.picker(true, cx)
                                })),
                        )
                        .child(
                            menu_row("choose-model")
                                .child(icon!("sliders-horizontal", 14.))
                                .child(theme::tr("Choose model", "选择模型"))
                                .on_click(cx.listener(|s, _, _, cx| s.panel("models", cx))),
                        );
                } else {
                    card = card
                        .w(px(264.))
                        .p(px(8.))
                        .rounded(px(16.))
                        .bg(theme::color(0x292929));
                    if !field(&self.ui.data, "text").is_empty() {
                        let mut reactions = div().flex().justify_between().mb(px(4.));
                        for (i, emoji) in ["🩷", "👍", "👎", "‼️", "😂", "✅", "👀"]
                            .into_iter()
                            .enumerate()
                        {
                            let key = field(&self.ui.data, "reaction");
                            let selected = self.ui.reactions.get(&key).is_some_and(|v| v == emoji);
                            reactions = reactions.child(
                                button(("react", i), 34.)
                                    .rounded_full()
                                    .text_size(px(18.))
                                    .when(selected, |d| d.bg(theme::color(0x393939)))
                                    .child(emoji)
                                    .on_click(cx.listener(move |s, _, w, cx| {
                                        if selected {
                                            s.ui.reactions.remove(&key);
                                        } else {
                                            s.ui.reactions.insert(key.clone(), emoji.into());
                                        }
                                        let _ = s.tx.send(
                                            json!({"op":"save-reactions","items":s.ui.reactions}),
                                        );
                                        s.close_panel(w, cx)
                                    })),
                            );
                        }
                        card = card.child(reactions).child(
                            {
                                let button = menu_row("reply-message").relative();
                                #[cfg(feature = "visual-check")]
                                let button = button.child(visual::measure(&visual::REPLY));
                                button
                            }
                            .text_size(px(13.))
                            .child("↩")
                            .child(theme::tr("Reply", "回复"))
                            .on_click(cx.listener(|s, _, w, cx| {
                                let text = field(&s.ui.data, "text");
                                let mut quote: String = text.chars().take(320).collect();
                                if quote.len() < text.len() {
                                    quote.push('…');
                                }
                                s.ui.quotes.insert(s.selected.clone(), quote);
                                s.drafts[&s.selected]
                                    .update(cx, |input, cx| input.replying(true, cx));
                                s.close_panel(w, cx);
                                Self::refresh_visible_change(w, cx);
                            })),
                        );
                        card = card.child(
                            menu_row("copy-message")
                                .text_size(px(13.))
                                .child(icon!("copy", 14.))
                                .child(theme::tr("Copy", "复制"))
                                .on_click(cx.listener(|s, _, w, cx| {
                                    let text = field(&s.ui.data, "text");
                                    s.close_panel(w, cx);
                                    s.copy_content(text, None, cx)
                                })),
                        );
                    }
                }
            }
            "task" | "actions" | "project-actions" => {
                let project = key == "project-actions";
                let pos = menu_position(self.ui.anchor, width, height, if project { 4 } else { 3 });
                layer = layer.pt(pos.y).pl(pos.x);
                card = card.w(px(168.)).rounded(px(9.)).p(px(4.)).gap_0();
                let id = self.ui.nav_id.clone();
                if project {
                    let path = id.clone();
                    let busy = self
                        .tasks
                        .iter()
                        .any(|t| t["workspace"] == id && t["activeRun"].is_string());
                    let (op, title) = if self.ui.archived {
                        ("project-restore", "Restore")
                    } else {
                        ("project-archive", "Archive")
                    };
                    card = card
                        .child(
                            menu_row("finder")
                                .child(icon!("folder-open", 14.))
                                .child(theme::tr("Show in Finder", "在 Finder 中显示"))
                                .on_click(cx.listener(move |s, _, w, cx| {
                                    cx.open_with_system(std::path::Path::new(&path));
                                    s.close_panel(w, cx)
                                })),
                        )
                        .child(
                            menu_row("copy-path")
                                .child(icon!("copy", 14.))
                                .child(theme::tr("Copy path", "复制路径"))
                                .on_click(cx.listener(move |s, _, w, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(id.clone()));
                                    s.close_panel(w, cx)
                                })),
                        )
                        .child(
                            menu_row(op)
                                .child(icon!("archive", 14.))
                                .child(title)
                                .when(busy, |d| d.opacity(0.4))
                                .when(!busy, |d| {
                                    d.on_click(cx.listener(move |s, _, _, cx| {
                                        s.panel_request(json!({"op":op,"target":s.ui.nav_id}), cx)
                                    }))
                                }),
                        )
                        .child(
                            danger_row()
                                .when(busy, |d| d.opacity(0.4))
                                .when(!busy, |d| {
                                    d.on_click(cx.listener(|s, _, _, cx| {
                                        s.panel("project-delete", cx);
                                        s.panel_request(
                                            json!({"op":"project-review","target":s.ui.nav_id}),
                                            cx,
                                        )
                                    }))
                                }),
                        );
                } else if let Some(task) = self.tasks.iter().find(|t| t["id"] == id) {
                    let title = field(task, "title");
                    let (op, label) = if task["archivedAt"].is_null() {
                        ("archive", "Archive")
                    } else {
                        ("restore", "Restore")
                    };
                    card = card
                        .child(
                            menu_row("rename")
                                .child(icon!("file-pen-line", 14.))
                                .child(theme::tr("Rename", "重命名"))
                                .on_click(cx.listener(move |s, _, w, cx| {
                                    s.start_edit(
                                        "rename",
                                        s.ui.nav_id.clone(),
                                        title.clone(),
                                        w,
                                        cx,
                                    )
                                })),
                        )
                        .child(
                            menu_row(op)
                                .child(icon!("archive", 14.))
                                .child(theme::label(label))
                                .on_click(cx.listener(move |s, _, _, cx| {
                                    s.panel_request(json!({"op":op,"target":s.ui.nav_id}), cx)
                                })),
                        )
                        .child(
                            danger_row().on_click(cx.listener(|s, _, _, cx| s.panel("delete", cx))),
                        );
                }
            }
            _ => {
                layer = layer.bg(rgba(0x00000055)).items_center().justify_center();
                card = card.w(px(480.)).child(theme::label("Devices"));
            }
        }
        #[cfg(feature = "visual-check")]
        if key == "task" {
            card = card.relative().child(visual::measure(&visual::MENU));
        }
        layer
            .child(
                card.when(self.ui.failed && key != "pair", |d| {
                    d.child(
                        div()
                            .text_color(crate::theme::color(0xf28484))
                            .child(theme::label("Unable to complete this action.")),
                    )
                })
                .when(
                    !matches!(
                        key,
                        "actions"
                            | "message-actions"
                            | "chat-add"
                            | "task"
                            | "project-actions"
                            | "project-delete"
                            | "rename"
                            | "delete"
                            | "edit-memory"
                    ),
                    |d| d.child(list),
                )
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .with_animation(
                    "show",
                    Animation::new(Duration::from_millis(160)),
                    |d, t| d.opacity(motion::ease(t)),
                ),
            )
            .into_any_element()
    }
}

#[::core::prelude::v1::test]
fn menu_tracks_trigger_and_flips_at_viewport_edges() {
    assert_eq!(
        menu_position(point(px(524.), px(38.)), 1440., 921., 3),
        point(px(516.), px(43.))
    );
    assert_eq!(
        menu_position(point(px(719.), px(535.)), 720., 540., 4),
        point(px(542.), px(372.))
    );
}

fn activity_record(id: impl Into<ElementId>, item: &Value, scheduled: bool) -> Stateful<Div> {
    let (status, color) = if scheduled {
        if item["lastStatus"] == "failed" {
            (
                theme::tr(
                    "Check failed · retrying automatically",
                    "检查失败 · 将自动重试",
                ),
                0xcf8383,
            )
        } else if item["status"] == "paused" {
            (theme::tr("Paused", "已暂停"), 0x929292)
        } else if item["nextRunAt"].is_number() {
            (theme::tr("Next", "下次"), 0x76ad91)
        } else {
            (theme::tr("Done", "已完成"), 0x929292)
        }
    } else {
        match field(item, "status").as_str() {
            "running" => (theme::tr("Running", "进行中"), 0x76ad91),
            "error" | "failed" => (theme::tr("Failed", "未完成"), 0xcf8383),
            _ => (theme::tr("Done", "已完成"), 0x929292),
        }
    };
    let date = field(item, theme::tr("timeEn", "timeZh"));
    row(id)
        .h_auto()
        .py(px(15.))
        .px(px(12.))
        .rounded(px(10.))
        .border_b_1()
        .border_color(theme::color(0x292929))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(13.))
                .line_height(px(19.5))
                .text_color(theme::color(0xe8e8e8))
                .child(field(item, if scheduled { "name" } else { "title" }))
                .child(
                    div()
                        .mt(px(6.))
                        .flex()
                        .items_center()
                        .gap(px(5.))
                        .text_size(px(11.))
                        .line_height(px(15.))
                        .text_color(theme::color(0x929292))
                        .when(!scheduled, |d| {
                            d.child(div().size(px(5.)).rounded_full().bg(rgb(color)))
                        })
                        .child(if date.is_empty() {
                            status.into()
                        } else {
                            format!("{status} · {date}")
                        }),
                ),
        )
        .child(icon!("chevron-right", 14.))
}
fn activity_heading(text: &'static str) -> Div {
    div()
        .px(px(12.))
        .pt(px(12.))
        .pb(px(4.))
        .text_size(px(11.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme::color(0x929292))
        .child(text)
}
