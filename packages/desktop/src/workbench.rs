mod syntax;
use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};

#[derive(Clone, Copy)]
enum Divider {
    Panel,
    Tree { panel: f32 },
}

#[derive(Clone, Copy)]
struct DividerDrag {
    divider: Divider,
    start_x: f32,
    width: f32,
    moved: bool,
}

impl Workbench {
    fn press(&mut self, divider: Divider, x: f32, width: f32) {
        self.drag = Some(DividerDrag {
            divider,
            start_x: x,
            width,
            moved: false,
        });
    }

    pub fn release(&mut self) -> bool {
        self.drag.take().is_some()
    }

    pub fn move_divider(&mut self, x: f32, max_panel: f32) -> bool {
        let Some(drag) = &mut self.drag else {
            return false;
        };
        let delta = x - drag.start_x;
        if !drag.moved && delta.abs() < 1. {
            return false;
        }
        drag.moved = true;
        match drag.divider {
            Divider::Panel => self.panel_width = Some((drag.width - delta).clamp(320., max_panel)),
            Divider::Tree { panel } => {
                self.tree_width = Some(drag.width + delta);
                self.tree_width = Some(self.width(panel));
            }
        }
        true
    }
}

#[derive(Default)]
pub struct Workbench {
    generation: u64,
    content_generation: u64,
    query: Option<Entity<TextInput>>,
    dirs: HashMap<String, Value>,
    expanded: HashSet<String>,
    results: Value,
    overview: Value,
    revision: String,
    files: Value,
    filter: String,
    collapsed: bool,
    refs_open: bool,
    selected: String,
    search: String,
    input: Option<Entity<TextInput>>,
    page: &'static str,
    params: Value,
    data: Value,
    error: String,
    image: Option<Arc<RenderImage>>,
    highlights: syntax::Highlights,
    panel_width: Option<f32>,
    tree_width: Option<f32>,
    drag: Option<DividerDrag>,
    confirm: Option<Value>,
    busy: bool,
}

impl Desktop {
    pub fn open_workbench(&mut self, cx: &mut Context<Self>) {
        self.workbench = Workbench {
            generation: self.workbench.generation + 1,
            panel_width: self.workbench.panel_width,
            tree_width: self.workbench.tree_width,
            ..Default::default()
        };
        let files = self.ui.panel == "browse";
        self.workbench.query = Some(editor(
            cx,
            if files {
                theme::tr("Search files", "搜索文件")
            } else {
                theme::tr("Search commits", "搜索提交")
            },
            false,
        ));
        let query = self.workbench.query.as_ref().unwrap().clone();
        query.update(cx, |q, _| q.font_size = if files { 10. } else { 11. });
        cx.observe(&query, move |s, q, cx| {
            let search = q.read(cx).content.trim().to_lowercase();
            if s.workbench.search == search {
                return;
            }
            s.workbench.search = search.clone();
            if files && s.ui.panel == "browse" {
                if search.is_empty() {
                    s.workbench.results = Value::Null;
                } else {
                    s.load_view("workspace.search", json!({"query":search}), cx)
                }
            }
            cx.notify()
        })
        .detach();
        self.load_view(
            if files {
                "workspace.list"
            } else {
                "git.overview"
            },
            json!({}),
            cx,
        )
    }
    fn load_view(&mut self, method: &'static str, p: Value, cx: &mut Context<Self>) {
        let view = self.ui.panel;
        let id = self.selected.clone();
        let Some(t) = self.current() else { return };
        let workspace = field(t, "workspace");
        if workspace.is_empty() {
            return;
        }
        let root = std::path::PathBuf::from(workspace);
        let state = &mut self.workbench;
        state.generation += 1;
        state.busy = true;
        state.confirm = None;
        state.error.clear();
        if method == "workspace.read" {
            state.content_generation = state.generation;
            state.selected = field(&p, "path");
            state.data = Value::Null;
            state.image = None;
        }
        let generation = state.generation;
        let payload = p.clone();
        let worker = cx.background_executor().spawn(async move {
            let mut result = shun_services::workbench::request(&root, &id, view, method, &payload);
            let image = match &mut result {
                Ok(v) if matches!(method, "workspace.read" | "git.filePreview") => {
                    prepare_preview(&root, v)
                }
                _ => None,
            };
            (result, image)
        });
        cx.spawn(async move |this, cx| {
            let (result, image) = worker.await;
            let _ = this.update(cx, |s, cx| {
                let state = &mut s.workbench;
                if state.generation != generation || s.ui.panel != view {
                    return;
                }
                state.busy = false;
                match result {
                    Ok(_) if method == "git.execute" => {
                        s.request("workspace");
                        s.load_view("git.overview", json!({}), cx)
                    }
                    Ok(v) if v["unavailable"] == "not-repository" => {
                        s.load_view("workspace.review.overview", json!({}), cx)
                    }
                    Ok(mut v) => {
                        match method {
                            "workspace.list" => {
                                state.dirs.insert(field(&p, "path"), v);
                                cx.notify();
                                return;
                            }
                            "workspace.search" => {
                                if p["query"] == state.search {
                                    state.results = v;
                                }
                                cx.notify();
                                return;
                            }
                            "git.overview" | "workspace.review.overview" => {
                                state.filter = field(&p, "ref");
                                if p["skip"].is_number() {
                                    if let Some(rows) = state.overview["commits"].as_array_mut() {
                                        rows.extend(
                                            v["commits"].as_array().cloned().unwrap_or_default(),
                                        );
                                    }
                                    state.overview["hasMore"] = v["hasMore"].clone();
                                    cx.notify();
                                    return;
                                }
                                state.overview = v;
                                state.selected.clear();
                                state.data = Value::Null;
                                state.image = None;
                                state.files = Value::Null;
                                let repo = &state.overview;
                                let rev = if repo["repository"]["files"]
                                    .as_array()
                                    .is_some_and(|a| a.is_empty())
                                {
                                    field(&repo["commits"][0], "oid")
                                } else {
                                    String::new()
                                };
                                s.select_revision(rev, cx);
                                return;
                            }
                            "git.commitFiles" => {
                                state.files = v["files"].take();
                                s.first_diff(cx);
                                return;
                            }
                            _ => {}
                        }
                        state.selected = field(&p, "path");
                        state.content_generation = generation;
                        state.page = method;
                        state.params = p;
                        state.image = image;
                        state.highlights = syntax::Highlights::default();
                        if method == "workspace.read"
                            && let Some(text) = v["text"].as_str()
                        {
                            let path = state.selected.clone();
                            let text = text.to_owned();
                            let parse = cx
                                .background_executor()
                                .spawn(async move { syntax::Highlights::parse(&path, &text) });
                            cx.spawn(async move |this, cx| {
                                let highlights = parse.await;
                                let _ = this.update(cx, |s, cx| {
                                    if s.workbench.content_generation == generation
                                        && s.ui.panel == view
                                    {
                                        s.workbench.highlights = highlights;
                                        cx.notify();
                                    }
                                });
                            })
                            .detach();
                        }
                        state.data = v;
                    }
                    Err(e) => state.error = e.to_string(),
                }
                cx.notify()
            });
        })
        .detach();
        cx.notify()
    }
    fn select_revision(&mut self, rev: String, cx: &mut Context<Self>) {
        let w = &mut self.workbench;
        w.revision = rev.clone();
        w.selected.clear();
        w.data = Value::Null;
        w.image = None;
        w.files = Value::Null;
        if !rev.is_empty() {
            self.load_view("git.commitFiles", json!({"revision":rev}), cx)
        } else {
            w.files = if w.overview["repository"].is_object() {
                w.overview["repository"]["files"].clone()
            } else {
                w.overview["files"].clone()
            };
            self.first_diff(cx)
        }
    }
    fn first_diff(&mut self, cx: &mut Context<Self>) {
        if let Some(f) = self.workbench.files.get(0).cloned() {
            self.select_diff(&f, cx)
        }
        cx.notify()
    }
    fn select_diff(&mut self, f: &Value, cx: &mut Context<Self>) {
        let w = &mut self.workbench;
        let path = field(f, "path");
        w.selected = path.clone();
        w.data = Value::Null;
        w.image = None;
        let method = if !w.overview["repository"].is_object() {
            "workspace.review.diff"
        } else if matches!(
            path.rsplit('.').next(),
            Some("png" | "jpg" | "jpeg" | "webp" | "gif")
        ) {
            "git.filePreview"
        } else {
            "git.diff"
        };
        let p = json!({"path":path,"working":w.revision.is_empty(),"revision":w.revision,"status":status(f)});
        self.load_view(method, p, cx)
    }
    fn ask_git(&mut self, p: Value, cx: &mut Context<Self>) {
        if self.workbench.busy {
            return;
        }
        self.workbench.input = match field(&p, "action").as_str() {
            "commit" => Some(editor(cx, tr("Commit message", "提交信息"), false)),
            "create-branch" => Some(editor(cx, tr("Branch name", "分支名称"), false)),
            "tag" => Some(editor(cx, tr("Tag name", "标签名称"), false)),
            "stash" => Some(editor(cx, tr("Message", "说明"), false)),
            _ => None,
        };
        self.workbench.confirm = Some(p);
        cx.notify()
    }
    fn max_workbench_width(&self, screen: f32) -> f32 {
        let sidebar = if self.sidebar { self.ui.width } else { 0. };
        (screen - sidebar - self.rail_width() - 360.).max(320.)
    }
    pub fn workbench_width(&self, screen: f32) -> f32 {
        self.workbench
            .panel_width
            .unwrap_or((screen * 0.38).min(720.))
            .clamp(320., self.max_workbench_width(screen))
    }
    // The handles occlude the root hitbox. Capture before child handlers so that
    // releasing over a handle or a preview always ends the gesture.
    pub fn divider_events(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let release = cx.listener(|s, _: &(), _, cx| {
            if s.workbench.release() {
                cx.notify()
            }
        });
        let movement = cx.listener(|s, e: &MouseMoveEvent, w, cx| {
            if s.workbench.drag.is_none() {
                return;
            }
            let changed = if e.dragging() && w.is_window_active() {
                let max = s.max_workbench_width(f32::from(w.viewport_size().width));
                s.workbench.move_divider(f32::from(e.position.x), max)
            } else {
                s.workbench.release()
            };
            if changed {
                cx.notify()
            }
        });
        let release = std::rc::Rc::new(release);
        canvas(
            |_, _, _| (),
            move |_, _, w, _| {
                let reset = release.clone();
                w.on_mouse_event(move |e: &MouseDownEvent, phase, w, cx| {
                    if phase == DispatchPhase::Capture && e.button == MouseButton::Left {
                        reset(&(), w, cx);
                    }
                });
                w.on_mouse_event(move |e: &MouseUpEvent, phase, w, cx| {
                    if phase == DispatchPhase::Capture && e.button == MouseButton::Left {
                        release(&(), w, cx);
                    }
                });
                w.on_mouse_event(move |e: &MouseMoveEvent, phase, w, cx| {
                    if phase == DispatchPhase::Capture {
                        movement(e, w, cx);
                    }
                });
            },
        )
        .absolute()
        .inset_0()
    }

    pub fn workbench_divider(&self, width: f32, cx: &Context<Self>) -> Stateful<Div> {
        let active = matches!(
            self.workbench.drag,
            Some(DividerDrag {
                divider: Divider::Panel,
                moved: true,
                ..
            })
        );
        chrome::resize_handle("workbench-split", if active { 1. } else { 0. })
            .right(px(width + self.rail_width() - chrome::DIVIDER_HALF))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |s, e: &MouseDownEvent, _, cx| {
                    if e.click_count == 2 {
                        s.workbench.panel_width = None;
                        s.workbench.release();
                    } else {
                        s.workbench
                            .press(Divider::Panel, f32::from(e.position.x), width);
                    }
                    cx.notify()
                }),
            )
    }
    pub fn workbench_panel(&mut self, width: f32, cx: &Context<Self>) -> Div {
        let w = &self.workbench;
        let files = self.ui.panel == "browse";
        let name = self
            .current()
            .map(|t| chrome::label(&field(t, "workspace")))
            .unwrap_or_default();
        let title = if files { tr("Files", "文件") } else { "Git" };
        let mut panel = column()
            .w(px(width))
            .flex_none()
            .h_full()
            .border_l_1()
            .border_color(color(chrome::DIVIDER_LINE))
            .bg(color(0x141414))
            .text_color(color(0xcbcbcb))
            .text_size(px(10.))
            .child(self.plugin_header(
                title,
                if files {
                    icon!("folder", 13.)
                } else {
                    icon!("git-history", 13.)
                },
                cx,
            ));
        if let Some(p) = w.confirm.clone() {
            let action = field(&p, "action");
            let details = p["paths"][0]
                .as_str()
                .or_else(|| p["ref"].as_str())
                .unwrap_or_default()
                .to_owned();
            let mut dialog = column()
                .w(px(300.))
                .rounded(px(12.))
                .p(px(16.))
                .gap(px(12.))
                .bg(color(0x212121))
                .child(
                    div()
                        .text_size(px(13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(action.clone()),
                )
                .child(details);
            if let Some(input) = &w.input {
                dialog = dialog.child(
                    div()
                        .rounded(px(6.))
                        .p(px(7.))
                        .bg(color(0x141414))
                        .child(input.clone()),
                )
            }
            return panel.child(
                column().flex_1().items_center().justify_center().child(
                    dialog.child(
                        line()
                            .justify_end()
                            .gap(px(12.))
                            .child(row("cancel-git").child(tr("Cancel", "取消")).on_click(
                                cx.listener(|s, _, _, cx| {
                                    s.workbench.confirm = None;
                                    cx.notify()
                                }),
                            ))
                            .child(row("apply-git").child(tr("Confirm", "确认")).on_click(
                                cx.listener(move |s, _, _, cx| {
                                    let mut args = p.clone();
                                    if let Some(input) = &s.workbench.input {
                                        let value = input.read(cx).content.trim();
                                        if value.is_empty() && action != "stash" {
                                            return;
                                        }
                                        args[if action == "commit" || action == "stash" {
                                            "message"
                                        } else {
                                            "name"
                                        }] = json!(value)
                                    }
                                    s.load_view("git.execute", args, cx)
                                }),
                            )),
                    ),
                ),
            );
        }
        let mut bar = line()
            .h(px(if files { 42. } else { 52. }))
            .flex_none()
            .px(px(9.))
            .gap(px(8.))
            .bg(color(0x181818))
            .border_b_1()
            .border_color(color(LINE));
        let snapshot = !files && w.overview["files"].is_array();
        if files || snapshot || width > 720. {
            bar = bar.child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(11.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(name.clone()),
            );
            if files && !w.selected.is_empty() {
                let path = w.selected.clone();
                bar = bar
                    .child(
                        div()
                            .max_w(relative(0.32))
                            .truncate()
                            .text_color(color(MUTED))
                            .child(format!("/ {path}")),
                    )
                    .child(
                        chrome::button("copy-path", 20.)
                            .child(icon!("copy", 12.))
                            .on_click(cx.listener(move |_, _, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(path.clone()))
                            })),
                    )
            }
        }
        if snapshot {
            bar = bar.child(
                row("init")
                    .child(tr("Initialize Git", "初始化 Git"))
                    .on_click(cx.listener(|s, _, _, cx| s.ask_git(json!({"action":"init"}), cx))),
            )
        } else if !files {
            bar = bar.child(
                control("refs", icon!("wb-sidebar", 14.)).on_click(cx.listener(|s, _, _, cx| {
                    s.workbench.refs_open = !s.workbench.refs_open;
                    cx.notify()
                })),
            );
            let mut ops = line()
                .id("operations")
                .flex_1()
                .min_w_0()
                .overflow_x_scroll();
            for (a, label, icon) in [
                ("commit", tr("Commit", "提交"), icon!("wb-commit", 17.)),
                ("pull", tr("Pull", "拉取"), icon!("wb-pull", 17.)),
                ("push", tr("Push", "推送"), icon!("wb-push", 17.)),
                ("fetch", tr("Fetch", "获取"), icon!("wb-fetch", 17.)),
                (
                    "create-branch",
                    tr("Branch", "分支"),
                    icon!("wb-branch", 17.),
                ),
                ("merge", tr("Merge", "合并"), icon!("wb-merge", 17.)),
                ("stash", tr("Stash", "贮藏"), icon!("wb-stash", 17.)),
            ] {
                if a == "pull" || a == "create-branch" {
                    ops = ops.child(
                        div()
                            .w(px(1.))
                            .h(px(36.))
                            .mx(px(5.))
                            .flex_none()
                            .bg(color(LINE)),
                    )
                }
                let ahead = w.overview["repository"][if a == "push" { "ahead" } else { "behind" }]
                    .as_u64()
                    .unwrap_or(0);
                ops = ops.child(
                    column()
                        .id(a)
                        .relative()
                        .w(px(43.))
                        .h(px(36.))
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .rounded(px(7.))
                        .hover(|s| s.bg(color(0x292929)))
                        .child(icon.text_color(color(0x92b2ee)))
                        .child(div().text_size(px(8.)).line_height(px(10.)).child(label))
                        .when(matches!(a, "push" | "pull") && ahead > 0, |d| {
                            d.child(
                                div()
                                    .absolute()
                                    .top_0()
                                    .right(px(match ahead {
                                        1..=9 => -2.,
                                        10..=99 => -5.,
                                        _ => -9.,
                                    }))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .h(px(13.))
                                    .min_w(px(13.))
                                    .rounded_full()
                                    .px(px(3.))
                                    .text_size(px(8.))
                                    .line_height(px(13.))
                                    .bg(color(0x91a5ec))
                                    .text_color(rgb(0xffffff))
                                    .child(if ahead > 99 {
                                        "99+".to_owned()
                                    } else {
                                        ahead.to_string()
                                    }),
                            )
                        })
                        .on_click(cx.listener(move |s, _, _, cx| {
                            if a == "merge" {
                                s.workbench.refs_open = true;
                                cx.notify();
                                return;
                            }
                            if a == "commit"
                                && !entries(&s.workbench.overview["repository"]["files"])
                                    .any(|f| f["staged"] == true)
                            {
                                s.select_revision(String::new(), cx);
                                s.workbench.error =
                                    tr("Stage files before committing.", "请先暂存文件。").into();
                                cx.notify();
                                return;
                            }
                            s.ask_git(json!({"action":a}), cx)
                        })),
                );
            }
            bar = bar.child(ops)
        }
        if let Some(input) = &w.query {
            bar = bar.child(
                line()
                    .w(px(if files {
                        (width * 0.38).min(190.)
                    } else {
                        (width - 439.).clamp(96., 126.)
                    }))
                    .h(px(if files { 28. } else { 30. }))
                    .gap(px(6.))
                    .px(px(7.))
                    .rounded(px(7.))
                    .bg(color(if files { 0x141414 } else { 0x212121 }))
                    .border_1()
                    .border_color(color(LINE))
                    .child(icon!("search", 13.))
                    .child(div().min_w_0().flex_1().child(input.clone())),
            )
        }
        bar = bar.child(
            control("refresh-view", icon!("wb-refresh", 14.))
                .on_click(cx.listener(|s, _, _, cx| s.open_workbench(cx))),
        );
        panel = panel.child(bar);
        if !w.error.is_empty() {
            panel = panel.child(
                div()
                    .px(px(12.))
                    .py(px(6.))
                    .text_color(rgb(0xd88787))
                    .child(w.error.clone()),
            )
        }
        panel.child(if files {
            self.files_panel(width, name, cx)
        } else {
            self.git_panel(width, snapshot, cx)
        })
    }
    pub fn plugin_header(&self, title: &'static str, icon: Svg, cx: &Context<Self>) -> Div {
        let key = self.ui.panel;
        line()
            .h(px(48.))
            .flex_none()
            .gap(px(7.))
            .pl(px(11.))
            .pr(px(8.))
            .border_b_1()
            .border_color(color(LINE))
            .child(icon)
            .child(
                div()
                    .flex_1()
                    .text_size(px(10.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .child(
                chrome::button("close-workbench", 25.)
                    .child(icon!("x", 13.))
                    .on_click(cx.listener(move |s, _, _, cx| s.panel(key, cx))),
            )
    }
    fn files_panel(&mut self, width: f32, name: String, cx: &Context<Self>) -> Div {
        let active = matches!(
            self.workbench.drag,
            Some(DividerDrag {
                divider: Divider::Tree { .. },
                moved: true,
                ..
            })
        );
        let w = &self.workbench;
        let mut body = div().flex().flex_1().min_h_0();
        let toggle = chrome::button("tree-toggle", 22.)
            .child(icon!("wb-panel", 14.))
            .on_click(cx.listener(|s, _, _, cx| {
                s.workbench.collapsed = !s.workbench.collapsed;
                cx.notify()
            }));
        if !w.collapsed {
            let mut rows = vec![];
            if !w.search.is_empty() {
                rows.extend(entries(&w.results["entries"]).map(|e| (e, 0)))
            } else {
                w.tree("", 0, &mut rows)
            }
            let tree_width = w.width(width);
            let mut tree = scroll("files-tree")
                .overflow_scroll()
                .flex()
                .flex_col()
                .items_start();
            if rows.is_empty() {
                tree = tree.child(div().p(px(12.)).text_color(color(MUTED)).child(if w.busy {
                    "…"
                } else if !w.search.is_empty() {
                    tr("No matching files", "没有匹配文件")
                } else {
                    tr("This folder is empty", "此文件夹为空")
                }))
            }
            for (i, (e, depth)) in rows.into_iter().enumerate() {
                let path = field(e, "path");
                let dir = e["kind"] == "directory";
                let open = w.expanded.contains(&path);
                let tint = match path.rsplit('.').next().unwrap_or("") {
                    "png" | "jpg" | "jpeg" | "gif" | "webp" => 0x8dbb87,
                    "pdf" => 0xd88787,
                    "mp3" | "wav" => 0xbc91d5,
                    "ts" | "tsx" | "js" | "rs" | "html" | "json" | "css" | "py" => 0x81a9d8,
                    _ => MUTED,
                };
                tree = tree.child(
                    item(("files-row", i), w.selected == path)
                        .flex_none()
                        .min_w(relative(1.))
                        .whitespace_nowrap()
                        .pl(px(8. + depth as f32 * 14.))
                        .gap(px(4.))
                        .text_size(px(9.5))
                        .child(if !dir {
                            div().w(px(13.))
                        } else {
                            div().child(if open {
                                icon!("chevron-down", 13.)
                            } else {
                                icon!("wb-forward", 13.)
                            })
                        })
                        .child(if dir {
                            icon!("wb-folder", 15.).text_color(color(0x91a5ec))
                        } else {
                            icon!("wb-file", 15.).text_color(color(tint))
                        })
                        .child(div().flex_none().child(if w.search.is_empty() {
                            field(e, "name")
                        } else {
                            path.clone()
                        }))
                        .on_click(cx.listener(move |s, _, _, cx| {
                            if dir {
                                if !s.workbench.expanded.remove(&path) {
                                    s.workbench.expanded.insert(path.clone());
                                    s.load_view("workspace.list", json!({"path":path}), cx)
                                }
                            } else {
                                s.load_view("workspace.read", json!({"path":path}), cx)
                            }
                            cx.notify()
                        })),
                )
            }
            body = body.child(
                column()
                    .w(px(tree_width))
                    .flex_none()
                    .bg(color(0x191919))
                    .border_r_1()
                    .border_color(color(chrome::DIVIDER_LINE))
                    .child(
                        head(40.)
                            .child(
                                div()
                                    .truncate()
                                    .flex_1()
                                    .text_size(px(9.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(name),
                            )
                            .child(toggle),
                    )
                    .child(tree),
            )
        } else {
            body = body.child(toggle)
        }
        let tree_width = w.width(width);
        let with_split = |body: Div| {
            body.when(!w.collapsed, |body| {
                body.child(
                    chrome::resize_handle("files-split", if active { 1. } else { 0. })
                        .left(px(tree_width - chrome::DIVIDER_HALF))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |s, e: &MouseDownEvent, _, cx| {
                                if e.click_count == 2 {
                                    s.workbench.tree_width = None;
                                    s.workbench.release();
                                } else {
                                    s.workbench.press(
                                        Divider::Tree { panel: width },
                                        f32::from(e.position.x),
                                        tree_width,
                                    );
                                }
                                cx.notify()
                            }),
                        ),
                )
            })
        };
        if w.selected.is_empty() {
            return with_split(
                body.child(
                    column()
                        .flex_1()
                        .justify_center()
                        .items_center()
                        .gap(px(6.))
                        .text_color(color(MUTED))
                        .child(icon!("wb-eye", 28.).text_color(color(0x6d6d6d)))
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(11.))
                                .text_color(color(0xcbcbcb))
                                .child(tr("Select a file to preview", "选择文件以预览")),
                        )
                        .child(
                            div()
                                .text_size(px(9.))
                                .child(tr("Code and images open here.", "在这里预览代码和图片。")),
                        ),
                ),
            );
        }
        let path = field(self.current().unwrap(), "workspace");
        let full = std::path::PathBuf::from(path).join(&w.selected);
        let open = full.clone();
        let fallback = full.clone();
        let mut tools = head(40.)
            .child(div().flex_1().truncate().child(chrome::label(&w.selected)))
            .child(
                chrome::button("reveal-file", 24.)
                    .child(icon!("folder-open", 14.))
                    .on_click(cx.listener(move |_, _, _, cx| cx.reveal_path(&full))),
            )
            .child(
                chrome::button("open-file", 24.)
                    .child(icon!("wb-external", 14.))
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.open_with_system(&open);
                    })),
            );
        for (key, label, offset) in [
            (
                "prev",
                "‹",
                w.data["offset"]
                    .as_u64()
                    .filter(|n| *n > 0)
                    .map(|n| n.saturating_sub(1048576)),
            ),
            ("next", "›", w.data["nextOffset"].as_u64()),
        ] {
            if let Some(n) = offset {
                tools = tools.child(row(key).child(label).on_click(cx.listener(
                    move |s, _, _, cx| {
                        s.load_view(
                            "workspace.read",
                            json!({"path":s.workbench.selected,"offset":n}),
                            cx,
                        )
                    },
                )))
            }
        }
        with_split(
            body.child(
                column()
                    .flex_1()
                    .min_w_0()
                    .child(tools)
                    .child(w.content(Some(fallback))),
            ),
        )
    }
    fn git_panel(&self, width: f32, snapshot: bool, cx: &Context<Self>) -> Div {
        let w = &self.workbench;
        let repo = &w.overview;
        let mut body = div().flex().flex_1().min_h_0();
        let mut main = column().flex_1();
        if !snapshot {
            if w.refs_open {
                let mut nav =
                    scroll("refs").child(item("head", w.filter.is_empty()).child("HEAD").on_click(
                        cx.listener(|s, _, _, cx| s.load_view("git.overview", json!({}), cx)),
                    ));
                for (kind, label) in [
                    ("branch", tr("Branches", "分支")),
                    ("tag", tr("Tags", "标签")),
                    ("remote-branch", tr("Remotes", "远程")),
                ] {
                    nav = nav.child(head(30.).child(label));
                    for (i, r) in entries(&repo["refs"])
                        .enumerate()
                        .filter(|(_, r)| r["kind"] == kind)
                    {
                        let name = field(r, "name");
                        let target = field(r, "fullName");
                        let checkout = target.clone();
                        let merge = target.clone();
                        nav = nav.child(
                            line()
                                .child(
                                    item(("ref", i), w.filter == target)
                                        .flex_1()
                                        .truncate()
                                        .child(name)
                                        .on_click(cx.listener(move |s, _, _, cx| {
                                            s.load_view("git.overview", json!({"ref":target}), cx)
                                        })),
                                )
                                .when(r["current"] != true, |d| {
                                    d.when(kind == "branch", |d| {
                                        d.child(
                                            chrome::button(("checkout", i), 20.)
                                                .child(icon!("wb-branch", 12.))
                                                .on_click(cx.listener(move |s, _, _, cx| {
                                                    s.ask_git(
                                                        json!({"action":"checkout","ref":checkout}),
                                                        cx,
                                                    )
                                                })),
                                        )
                                    })
                                    .child(
                                        chrome::button(("merge", i), 20.)
                                            .child(icon!("wb-merge", 12.))
                                            .on_click(cx.listener(move |s, _, _, cx| {
                                                s.ask_git(json!({"action":"merge","ref":merge}), cx)
                                            })),
                                    )
                                }),
                        );
                    }
                }
                body = body.child(
                    column()
                        .w(px(if width <= 720. { 145. } else { 176. }))
                        .border_r_1()
                        .border_color(color(LINE))
                        .child(nav),
                )
            }
            let n = entries(&repo["commits"]).count();
            let count = entries(&repo["repository"]["files"]).count();
            let mut history = scroll("history");
            if count > 0 {
                history = history.child(
                    item("working", w.revision.is_empty())
                        .pl(px(12.))
                        .child(format!("{} · {count}", tr("Working tree", "工作区")))
                        .on_click(cx.listener(|s, _, _, cx| s.select_revision(String::new(), cx))),
                )
            }
            for (i, c) in entries(&repo["commits"]).enumerate() {
                let id = field(c, "oid");
                let subject = field(c, "subject");
                let author = field(c, "authorName");
                if !w.search.is_empty()
                    && !format!("{id} {subject} {author}")
                        .to_lowercase()
                        .contains(&w.search)
                {
                    continue;
                }
                let mut r = item(("history", i), w.revision == id)
                    .px_0()
                    .h(px(32.))
                    .border_b_1()
                    .border_color(color(LINE))
                    .child(
                        line()
                            .w(px(52.))
                            .flex_none()
                            .h_full()
                            .pl(px(4.))
                            .child(div().w(px(2.)).ml(px(2.)).h_full().bg(rgb(0x3676ba)))
                            .child(
                                div()
                                    .ml(px(-5.))
                                    .size(px(8.))
                                    .rounded_full()
                                    .border_2()
                                    .border_color(color(0x141414))
                                    .bg(rgb(0x549ef0)),
                            ),
                    )
                    .child(
                        div()
                            .max_w(relative(0.52))
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(color(0xeeeeee))
                            .child(subject),
                    );
                for badge in entries(&c["refs"]).take(2) {
                    if let Some(b) = badge.as_str() {
                        r = r.child(
                            div()
                                .ml(px(6.))
                                .px(px(5.))
                                .rounded(px(3.))
                                .text_size(px(8.))
                                .bg(color(0x154f7d))
                                .child(b.to_owned()),
                        )
                    }
                }
                history = history.child(
                    r.child(div().flex_1())
                        .child(
                            div()
                                .truncate()
                                .text_size(px(8.5))
                                .text_color(color(MUTED))
                                .child(format!("{}   {:.7}   ", author, id)),
                        )
                        .on_click(
                            cx.listener(move |s, _, _, cx| s.select_revision(id.clone(), cx)),
                        ),
                );
            }
            if repo["hasMore"] == true {
                history = history.child(
                    item("more-history", false)
                        .child(tr("Load more", "加载更多"))
                        .on_click(cx.listener(move |s, _, _, cx| {
                            s.load_view(
                                "git.overview",
                                json!({"skip":n,"ref":s.workbench.filter}),
                                cx,
                            )
                        })),
                )
            }
            let filter = if w.filter.is_empty() {
                "HEAD"
            } else {
                &w.filter
            };
            main = main.child(
                column()
                    .h(relative(if width <= 720. { 0.4 } else { 0.42 }))
                    .border_b_1()
                    .border_color(color(LINE))
                    .child(
                        head(31.)
                            .text_color(color(MUTED))
                            .child(format!("{filter} · {n}")),
                    )
                    .child(history),
            );
        }
        if let Some(c) = entries(&repo["commits"]).find(|c| c["oid"] == w.revision) {
            main = main.child(
                column()
                    .flex_none()
                    .h(px(52.))
                    .justify_center()
                    .px(px(12.))
                    .bg(color(0x181818))
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(12.))
                            .child(field(c, "subject")),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(9.))
                            .text_color(color(MUTED))
                            .child(format!(
                                "{} · {} · {:.7}",
                                field(c, "authorName"),
                                field(c, "authoredAt"),
                                w.revision
                            )),
                    ),
            );
        } else {
            main =
                main.child(head(36.).child(tr("Changes", "更改")).when(snapshot, |d| {
                    d.child(item("init", false).child("git init").on_click(
                        cx.listener(|s, _, _, cx| s.ask_git(json!({"action":"init"}), cx)),
                    ))
                }))
        }
        let mut files = scroll("changes");
        for (i, f) in entries(&w.files).enumerate() {
            let path = field(f, "path");
            let file = f.clone();
            let staged = f["staged"] == true;
            files=files.child(line().child(item(("change",i),w.selected==path).flex_1().gap(px(7.)).child(div().text_color(rgb(0xe4a665)).child(status(f))).child(div().truncate().child(path.clone())).on_click(cx.listener(move|s,_,_,cx|s.select_diff(&file,cx)))).when(!snapshot&&w.revision.is_empty(),|d|d.child(chrome::button(("stage",i),22.).child(if staged{icon!("wb-checked",14.)}else{icon!("wb-unchecked",14.)}).on_click(cx.listener(move|s,_,_,cx|s.ask_git(json!({"action":if staged{"unstage"}else{"stage"},"paths":[path]}),cx))))));
        }
        body.child(
            main.child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .border_t_1()
                    .border_color(color(LINE))
                    .child(
                        column()
                            .w(px(165.))
                            .flex_none()
                            .p(px(5.))
                            .border_r_1()
                            .border_color(color(LINE))
                            .child(files),
                    )
                    .child(w.content(None)),
            ),
        )
    }
}
use theme::{color, tr};
const LINE: u32 = 0x2b2b2b;
const MUTED: u32 = 0x929292;
fn entries(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}
fn status(f: &Value) -> String {
    ["status", "worktree", "index"]
        .iter()
        .filter_map(|k| f[*k].as_str())
        .find(|s| !s.trim().is_empty())
        .unwrap_or("")
        .to_owned()
}
fn line() -> Div {
    div().flex().items_center()
}
fn column() -> Div {
    div().flex().flex_col().min_h_0().min_w_0()
}
fn control(id: &'static str, icon: Svg) -> Stateful<Div> {
    chrome::button(id, 30.)
        .child(icon)
        .bg(color(0x212121))
        .border_1()
        .border_color(color(LINE))
}
fn head(height: f32) -> Div {
    line()
        .flex_none()
        .h(px(height))
        .px(px(10.))
        .gap(px(6.))
        .bg(color(0x181818))
        .border_b_1()
        .border_color(color(LINE))
}
fn scroll(id: &'static str) -> Stateful<Div> {
    div()
        .flex_1()
        .min_h_0()
        .min_w_0()
        .id(id)
        .overflow_y_scroll()
}
fn item(id: impl Into<ElementId>, active: bool) -> Stateful<Div> {
    line()
        .id(id)
        .cursor_pointer()
        .hover(|s| s.bg(color(0x292929)))
        .when(active, |s| s.bg(color(0x242424)))
        .h(px(28.))
        .px(px(7.))
        .min_w_0()
}
impl Workbench {
    fn width(&self, panel: f32) -> f32 {
        self.tree_width
            .unwrap_or((panel * 0.44).min(320.))
            .clamp(120., (panel - 170.).max(120.))
    }

    fn tree<'a>(&'a self, path: &str, depth: usize, out: &mut Vec<(&'a Value, usize)>) {
        if depth > 20 {
            return;
        }
        if let Some(v) = self.dirs.get(path) {
            for f in entries(&v["entries"]) {
                out.push((f, depth));
                let p = field(f, "path");
                if self.expanded.contains(&p) {
                    self.tree(&p, depth + 1, out)
                }
            }
        }
    }
    fn content(&self, fallback: Option<std::path::PathBuf>) -> Stateful<Div> {
        let mut view = div()
            .id(("workbench-content", self.content_generation))
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_scroll()
            .bg(color(0x121212));
        if let Some(image) = &self.image {
            return view.bg(color(0x393939)).child(
                img(image.clone())
                    .size_full()
                    .object_fit(ObjectFit::Contain),
            );
        }
        let diff = self.data.as_str().is_some();
        let text = self
            .data
            .as_str()
            .or_else(|| self.data["text"].as_str())
            .unwrap_or("");
        if text.is_empty() {
            let msg = if self.busy {
                tr("Loading…", "正在加载…")
            } else if self.data["size"] == 0 {
                tr("Empty file", "空文件")
            } else if diff {
                tr("No text changes", "没有文本变更")
            } else if self.data["imageFailed"] == true {
                tr("Image preview unavailable", "图片无法预览")
            } else {
                tr("Preview unavailable", "此文件无法预览")
            };
            let mut empty = view
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(10.))
                .text_color(color(MUTED))
                .child(icon!("wb-file", 24.))
                .child(msg);
            if let Some(size) = self.data["size"].as_u64() {
                empty = empty.child(format!("{size} B"));
            }
            if let Some(path) = fallback
                && !self.busy
                && self.data["size"].as_u64().is_some_and(|n| n > 0)
            {
                empty = empty.child(
                    row("open-externally")
                        .child(tr("Open in Default App", "用默认应用打开"))
                        .on_click(move |_, _, cx| {
                            cx.open_with_system(&path);
                        }),
                );
            }
            return empty;
        }
        view = view.flex().flex_col().items_start();
        let light = theme::light();
        for (i, t) in text.lines().take(syntax::LINE_LIMIT).enumerate() {
            let bg = if diff && t.starts_with('+') {
                if light { 0xe3f6e9 } else { 0x143528 }
            } else if diff && t.starts_with('-') {
                if light { 0xffe7e8 } else { 0x3d2025 }
            } else {
                0x121212
            };
            view = view.child(
                line()
                    .h(px(16.))
                    .flex_none()
                    .min_w(relative(1.))
                    .bg(color(bg))
                    .font_family(crate::theme::mono())
                    .whitespace_nowrap()
                    .child(
                        div()
                            .w(px(45.))
                            .flex_none()
                            .mr(px(6.))
                            .text_right()
                            .text_color(color(MUTED))
                            .child((i + 1).to_string()),
                    )
                    .child(div().flex_none().child(self.highlights.line(i, t, light))),
            )
        }
        if text.lines().nth(syntax::LINE_LIMIT).is_some() {
            view = view.child(tr("Showing first 3000 lines", "仅显示前 3000 行"))
        }
        view
    }
}

fn prepare_preview(root: &std::path::Path, data: &mut Value) -> Option<Arc<RenderImage>> {
    let encoded = data["data"].take();
    let mut bytes = STANDARD.decode(encoded.as_str()?).ok()?;
    if data["offset"].as_u64().unwrap_or(0) == 0 && image::guess_format(&bytes).is_ok() {
        data["imageFailed"] = json!(true);
        if data["nextOffset"].take().is_number() {
            bytes = shun_services::workbench::image_bytes(root, &field(data, "path")).ok()?;
        }
        let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
            .with_guessed_format()
            .ok()?;
        let mut limits = image::Limits::default();
        limits.max_alloc = Some(256 << 20);
        reader.limits(limits);
        let picture = reader.decode().ok()?;
        let mut pixels = if picture.width().max(picture.height()) > 2048 {
            picture.thumbnail(2048, 2048)
        } else {
            picture
        }
        .into_rgba8();
        for pixel in pixels.pixels_mut() {
            pixel.0.swap(0, 2);
        }
        data["imageFailed"] = json!(false);
        return Some(Arc::new(RenderImage::new([image::Frame::new(pixels)])));
    }
    if bytes.contains(&0)
        || bytes
            .iter()
            .filter(|&&b| b < 8 || (14..27).contains(&b))
            .count()
            > bytes.len() / 20
    {
        data["nextOffset"] = Value::Null;
    } else {
        data["text"] = json!(String::from_utf8_lossy(&bytes));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{Engine, STANDARD, Workbench, json, prepare_preview};
    #[test]
    fn only_the_pressed_divider_moves_until_release() {
        let mut w = Workbench::default();
        w.press(super::Divider::Panel, 400., 550.);
        assert!(!w.move_divider(400., 900.));
        assert!(w.move_divider(450., 900.));
        w.press(super::Divider::Tree { panel: 500. }, 650., 200.);
        assert!(w.move_divider(690., 900.));
        assert!(w.release());
        assert!(!w.move_divider(800., 900.));
        assert_eq!(w.panel_width, Some(500.));
        assert_eq!(w.tree_width, Some(240.));
    }

    #[test]
    fn tree_resizing_leaves_room_for_the_file() {
        let mut w = Workbench::default();
        assert!(w.width(548.) > 230.);
        w.press(super::Divider::Tree { panel: 548. }, 700., 200.);
        w.move_divider(804., 900.);
        assert_eq!(w.width(548.), 304.);
        assert_eq!(w.width(320.), 150.);
        w.move_divider(0., 900.);
        assert_eq!(w.width(548.), 120.);
    }
    #[test]
    fn file_previews_distinguish_images_binary_and_text() {
        let root = std::path::Path::new(".");
        let mut png = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgba8(64, 128)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let mut image = json!({"data":STANDARD.encode(png.get_ref())});
        assert!(prepare_preview(root, &mut image).is_some());
        let mut broken = json!({"data":STANDARD.encode(&png.get_ref()[..12])});
        assert!(prepare_preview(root, &mut broken).is_none());
        assert_eq!(broken["imageFailed"], true);
        let mut binary = json!({"data":STANDARD.encode([0,255,1]),"nextOffset":3});
        assert!(prepare_preview(root, &mut binary).is_none());
        assert!(binary["text"].is_null() && binary["nextOffset"].is_null());
        let mut log = json!({"data":STANDARD.encode("日志".repeat(500)),"nextOffset":3000});
        assert!(prepare_preview(root, &mut log).is_none());
        assert_eq!(log["text"], "日志".repeat(500));
        assert_eq!(log["nextOffset"], 3000);
    }
}
