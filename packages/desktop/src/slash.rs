use super::*;
#[derive(Default)]
pub struct Palette {
    pub skills: Value,
    pub selected: HashMap<String, Value>,
    query: String,
    pub index: usize,
    pub dismissed: bool,
    scroll: ScrollHandle,
    opened: Option<Instant>,
}
struct Item {
    command: &'static str,
    label: String,
    detail: String,
    icon: Svg,
    skill: Option<Value>,
    disabled: bool,
}
impl Desktop {
    pub fn refresh_slash(&mut self, cx: &mut Context<Self>) {
        let input = self.drafts[&self.selected].read(cx);
        let text = input.content.as_ref();
        let text = if input.marked_range.is_none()
            && text.starts_with('/')
            && !text.contains(char::is_whitespace)
        {
            text
        } else {
            ""
        };
        if self.palette.query != text {
            if self.palette.query.is_empty() && !text.is_empty() {
                self.request("palette");
                self.palette.opened = Some(Instant::now());
            }
            self.palette.query = text.to_owned();
            self.palette.dismissed = false;
            self.palette.index = 0;
            self.palette.scroll = Default::default();
        }
        cx.notify()
    }
    fn commands(&self) -> Vec<Item> {
        let mut items = vec![];
        if self.palette.dismissed
            || !self.ui.panel.is_empty()
            || self.preview.is_some()
            || self.terminal.is_some()
        {
            return items;
        }
        let Some(query) = self.palette.query.strip_prefix('/') else {
            return items;
        };
        let query = query.to_lowercase();
        let conversation = !self.turns.is_empty();
        for (command, label, detail, icon) in [
            (
                "archive",
                theme::tr("Archive", "归档任务"),
                theme::tr("Archive the current task", "归档当前任务"),
                icon!("archive", 16.),
            ),
            (
                "review",
                theme::tr("Review changes", "审查变更"),
                theme::tr("Review current workspace changes", "查看当前工作区变更"),
                icon!("file-diff", 16.),
            ),
            (
                "model",
                theme::tr("Model", "模型"),
                theme::tr("Choose the active model", "选择当前模型"),
                icon!("cpu", 16.),
            ),
            (
                "rename",
                theme::tr("Rename", "重命名"),
                theme::tr("Rename the current task", "重命名当前任务"),
                icon!("file-pen-line", 16.),
            ),
            (
                "new",
                theme::tr("New task", "新建任务"),
                theme::tr("Start a new task", "开始一个新任务"),
                icon!("plus", 16.),
            ),
            (
                "status",
                theme::tr("Task status", "任务状态"),
                theme::tr(
                    "Show environment, changes, and processes",
                    "查看环境、变更和后台程序",
                ),
                icon!("sliders-horizontal", 16.),
            ),
            (
                "plugins",
                theme::tr("Plugins", "插件"),
                theme::tr(
                    "Open installed and available plugins",
                    "管理已安装和可用插件",
                ),
                icon!("blocks", 16.),
            ),
            (
                "skills",
                theme::tr("Skills", "技能"),
                theme::tr("Open installed Agent Skills", "管理已安装的技能"),
                icon!("puzzle", 16.),
            ),
            (
                "settings",
                theme::tr("Settings", "设置"),
                theme::tr("Open Shun settings", "打开 Shun 设置"),
                icon!("settings", 16.),
            ),
        ] {
            if command == "review" && self.ui.project["review"] != true {
                continue;
            }
            if !conversation && matches!(command, "archive" | "new" | "status" | "rename") {
                continue;
            }
            if command.starts_with(&query) || (command == "rename" && "name".starts_with(&query)) {
                items.push(Item {
                    command,
                    label: label.into(),
                    detail: if command == "model" && !self.model.is_empty() {
                        self.model.clone()
                    } else {
                        detail.into()
                    },
                    icon,
                    skill: None,
                    disabled: command == "archive" && self.running,
                })
            }
        }
        for skill in self.palette.skills.as_array().into_iter().flatten() {
            let label = field(skill, "name");
            let detail = field(skill, "description");
            if skill["enabled"] == true
                && (label.to_lowercase().contains(&query) || detail.to_lowercase().contains(&query))
            {
                items.push(Item {
                    command: "skill",
                    label,
                    detail,
                    icon: icon!("puzzle", 16.),
                    skill: Some(skill.clone()),
                    disabled: false,
                })
            }
        }
        items
    }
    pub fn dismiss_slash(&mut self, cx: &mut Context<Self>) -> bool {
        if self.commands().is_empty() {
            return false;
        }
        self.palette.dismissed = true;
        cx.notify();
        true
    }
    pub fn reset_slash(&mut self, cx: &mut Context<Self>) {
        self.palette.query.clear();
        self.palette.skills = Value::Null;
        self.refresh_slash(cx)
    }
    pub fn move_slash(&mut self, step: isize, cx: &mut Context<Self>) {
        let len = self.commands().len();
        if len == 0 {
            return;
        }
        self.palette.index = (self.palette.index as isize + step).rem_euclid(len as isize) as usize;
        self.palette.scroll.scroll_to_item(self.palette.index);
        cx.notify()
    }
    pub fn accept_slash(&mut self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(item) = self.commands().into_iter().nth(self.palette.index) else {
            return false;
        };
        if item.disabled {
            return true;
        }
        self.drafts[&self.selected].update(cx, |v, cx| v.reset(w, cx));
        self.palette.query.clear();
        match item.command {
            "archive" => {
                let _ = self.tx.send(json!({"op":"archive","target":self.selected}));
            }
            "new" => self.select(String::new(), w, cx),
            "model" => self.panel("models", cx),
            "rename" => self.start_edit(
                "rename",
                self.selected.clone(),
                self.current()
                    .map(|t| field(t, "title"))
                    .unwrap_or_default(),
                w,
                cx,
            ),
            "review" => self.panel("review", cx),
            "status" => self.panel("background", cx),
            "skill" => {
                self.palette
                    .selected
                    .insert(self.selected.clone(), item.skill.unwrap());
                self.drafts[&self.selected].focus_handle(cx).focus(w, cx);
            }
            page => self.show_page(page, w, cx),
        }
        cx.notify();
        true
    }
    pub fn slash_menu(&self, w: &mut Window, cx: &Context<Self>) -> Option<Stateful<Div>> {
        let items = self.commands();
        if items.is_empty() {
            return None;
        }
        let t = motion::ease(
            self.palette
                .opened
                .map_or(1., |v| v.elapsed().as_secs_f32() / 0.16),
        );
        if t < 1. {
            w.request_animation_frame()
        }
        let mut menu = div()
            .id("slash-menu")
            .absolute()
            .bottom_full()
            .mb(px(8. * t))
            .w_full()
            .p(px(4.))
            .max_h((w.viewport_size().height - px(220.)).clamp(px(50.), px(380.)))
            .rounded(px(14.))
            .bg(theme::color(0x1e1e1e))
            .border_1()
            .border_color(theme::color(0x383838))
            .shadow_lg()
            .opacity(t)
            .occlude()
            .overflow_y_scroll()
            .track_scroll(&self.palette.scroll)
            .on_mouse_down_out(cx.listener(|s, _, _, cx| {
                s.dismiss_slash(cx);
            }));
        let mut first = true;
        for (i, item) in items.into_iter().enumerate() {
            let active = self.palette.index == i;
            let heading = first && item.skill.is_some();
            first &= !heading;
            let mut edge = rgb(theme::accent());
            edge.a = 0.16;
            menu = menu.child(
                div()
                    .when(heading, |d| {
                        d.child(
                            div()
                                .pl(px(10.))
                                .py(px(5.))
                                .text_size(px(11.))
                                .text_color(theme::color(0x929292))
                                .child(theme::label("Skills")),
                        )
                    })
                    .child(
                        div()
                            .id(("cmd", i))
                            .h(px(36.))
                            .mb(px(1.))
                            .flex()
                            .items_center()
                            .gap(px(9.))
                            .rounded(px(8.))
                            .px(px(9.))
                            .cursor_pointer()
                            .text_size(px(13.))
                            .when(active, |d| {
                                d.bg(theme::selection())
                                    .border_1()
                                    .border_color(edge)
                                    .px(px(8.))
                            })
                            .when(item.disabled, |d| d.opacity(0.38))
                            .child(item.icon)
                            .child(
                                div()
                                    .flex()
                                    .w(relative(0.35))
                                    .min_w(px(140.))
                                    .gap(px(8.))
                                    .items_center()
                                    .child(div().truncate().child(item.label))
                                    .when(item.skill.is_none(), |d| {
                                        d.child(
                                            div()
                                                .font_family(crate::theme::mono())
                                                .text_size(px(11.))
                                                .text_color(theme::color(0x929292))
                                                .child(format!("/{}", item.command)),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(12.))
                                    .text_color(theme::color(0x929292))
                                    .child(item.detail),
                            )
                            .on_mouse_move(cx.listener(move |s, _, _, cx| {
                                if s.palette.index != i {
                                    s.palette.index = i;
                                    cx.notify()
                                }
                            }))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |s, _, w, cx| {
                                    cx.stop_propagation();
                                    s.palette.index = i;
                                    s.accept_slash(w, cx);
                                }),
                            ),
                    ),
            );
        }
        Some(menu)
    }
}
