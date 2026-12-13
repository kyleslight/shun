use super::*;
use chrome::{button, label};

fn changes() -> &'static str {
    theme::tr("Changes", "更改")
}

fn environment_line(id: &'static str, icon: Svg, name: String, detail: String) -> Stateful<Div> {
    base_row(id)
        .gap(px(8.))
        .px(px(9.))
        .text_size(px(11.))
        .text_color(theme::color(0xcbcbcb))
        .child(
            div()
                .w(px(18.))
                .flex_none()
                .child(icon.text_color(theme::color(0x929292))),
        )
        .child(div().flex_1().min_w_0().truncate().child(name))
        .child(
            div()
                .text_size(px(9.))
                .text_color(theme::color(0x737373))
                .child(detail),
        )
}
impl Desktop {
    pub fn has_rail(&self) -> bool {
        !self.personal()
            && !matches!(self.ui.panel, "plugins" | "skills" | "schedules")
            && (self.ui.project["review"] == true || self.ui.project["files"] == true)
    }
    pub fn rail_width(&self) -> f32 {
        if self.has_rail() { 38. } else { 0. }
    }
    pub fn project_rail(&self, cx: &Context<Self>) -> Div {
        let rail_button = |key: &'static str, icon: Svg| {
            button(key, 30.)
                .when(self.ui.panel == key, |d| d.bg(theme::color(0x2a2a2a)))
                .child(icon.text_color(theme::color(0x737373)))
                .on_click(cx.listener(move |s, _, _, cx| s.panel(key, cx)))
        };
        div()
            .w(px(38.))
            .flex_none()
            .flex()
            .flex_col()
            .items_center()
            .py(px(9.))
            .gap(px(4.))
            .bg(theme::color(0x191919))
            .border_l_1()
            .border_color(theme::color(0x2a2a2a))
            .when(self.ui.project["files"] == true, |d| {
                d.child(rail_button("browse", icon!("folder", 16.)))
            })
            .when(self.ui.project["review"] == true, |d| {
                d.child(rail_button("review", icon!("git-history", 16.)))
            })
            .child(
                button("rail-plugins", 30.)
                    .mt_auto()
                    .child(icon!("blocks", 15.).text_color(theme::color(0x737373)))
                    .on_click(cx.listener(|s, _, w, cx| s.show_page("plugins", w, cx))),
            )
    }
    fn divergence(&self) -> String {
        let a = self.ui.project["ahead"].as_u64().unwrap_or(0);
        let b = self.ui.project["behind"].as_u64().unwrap_or(0);
        if a + b == 0 {
            String::new()
        } else {
            format!("↑{a} ↓{b}")
        }
    }
    pub fn branch_button(&self, cx: &Context<Self>) -> impl IntoElement {
        let delta = self.divergence();
        row("branch")
            .h(px(30.))
            .px(px(7.))
            .mr(px(10.))
            .gap(px(6.))
            .max_w(px(180.))
            .rounded(px(7.))
            .border_1()
            .border_color(theme::color(0x2a2a2a))
            .bg(theme::color(0x212121))
            .text_size(px(10.))
            .child(icon!("git-branch", 12.))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .child(field(&self.ui.project, "head")),
            )
            .when(!delta.is_empty(), |d| {
                d.child(
                    div()
                        .text_size(px(9.))
                        .text_color(theme::color(0x838383))
                        .child(delta),
                )
            })
            .on_click(cx.listener(|s, _, _, cx| s.panel("review", cx)))
    }
    pub fn environment_rows(&self, cx: &Context<Self>) -> Div {
        let path = self
            .current()
            .map(|t| field(t, "workspace"))
            .unwrap_or_else(|| self.ui.workspace.clone());
        let count = self.ui.project["count"]
            .as_u64()
            .map(|v| v.to_string())
            .unwrap_or_default();
        let project = if path.is_empty() {
            theme::tr("No project", "未选项目").into()
        } else {
            label(&path)
        };
        div()
            .child(
                environment_line("changes", icon!("file-diff", 14.), changes().into(), count)
                    .when(self.ui.project["review"] == true, |d| {
                        d.hover(|d| {
                            d.bg(theme::color(0x262626))
                                .text_color(theme::color(0xeeeeee))
                        })
                        .on_click(cx.listener(|s, _, _, cx| s.panel("review", cx)))
                    })
                    .when(self.ui.project["review"] != true, |d| {
                        d.opacity(0.5).cursor_default()
                    }),
            )
            .child(
                environment_line(
                    "workspace",
                    icon!("folder-open", 14.),
                    project,
                    theme::label("Local").into(),
                )
                .on_click(move |_, _, cx| {
                    if !path.is_empty() {
                        cx.reveal_path(path.as_ref())
                    }
                }),
            )
            .when(self.ui.project["head"].is_string(), |d| {
                d.child(
                    environment_line(
                        "env-branch",
                        icon!("git-branch", 14.),
                        field(&self.ui.project, "head"),
                        self.divergence(),
                    )
                    .on_click(cx.listener(|s, _, _, cx| s.panel("review", cx))),
                )
            })
    }
    fn load_workspace(&mut self, key: &'static str, path: String, cx: &mut Context<Self>) {
        self.ui.panel = key;
        self.ui.data = Value::Null;
        self.ui.failed = false;
        let _ = self
            .tx
            .send(json!({"op":key,"target":path,"id":self.selected}));
        cx.notify()
    }
    pub fn workspace_content(&self, key: &str, cx: &Context<Self>) -> Div {
        let mut content = div().flex().flex_col().text_size(px(12.));
        if key == "patch" {
            return content
                .child(
                    row("back")
                        .child(icon!("arrow-left", 14.))
                        .child(changes())
                        .on_click(cx.listener(|s, _, _, cx| s.panel("review", cx))),
                )
                .child(
                    div()
                        .font_family("Menlo")
                        .text_size(px(11.))
                        .line_height(px(17.))
                        .child(self.ui.data.as_str().unwrap_or_default().to_owned()),
                );
        }
        let browse = key == "browse";
        let title = if browse {
            label(&field(&self.ui.data, "path"))
        } else {
            changes().into()
        };
        content = content.child(
            div()
                .px(px(9.))
                .py(px(6.))
                .truncate()
                .font_weight(FontWeight::SEMIBOLD)
                .child(title),
        );
        if browse && let Some(parent) = self.ui.data["parent"].as_str() {
            let path = parent.to_owned();
            content =
                content.child(
                    row("parent")
                        .child(icon!("arrow-left", 14.))
                        .child(label(&path))
                        .on_click(cx.listener(move |s, _, _, cx| {
                            s.load_workspace("browse", path.clone(), cx)
                        })),
                );
        }
        let items = if browse {
            &self.ui.data["entries"]
        } else {
            &self.ui.project["changes"]
        };
        if let Some(entries) = items.as_array() {
            if entries.is_empty() {
                content = content.child(div().p(px(10.)).text_color(theme::color(0x929292)).child(
                    if browse {
                        theme::tr("Empty folder", "空文件夹")
                    } else {
                        theme::tr("No changes", "暂无更改")
                    },
                ));
            }
            for (i, f) in entries.iter().enumerate() {
                let path = field(f, "path");
                let folder = f["kind"] == "directory";
                let name = if browse {
                    field(f, "name")
                } else {
                    path.clone()
                };
                content = content.child(
                    row(("entry", i))
                        .h(px(30.))
                        .when(browse, |d| {
                            d.child(if folder {
                                icon!("folder", 14.)
                            } else {
                                icon!("file", 14.)
                            })
                        })
                        .when(!browse, |d| {
                            d.child(
                                div()
                                    .w(px(18.))
                                    .text_color(theme::color(0x91a5ec))
                                    .child(field(f, "status")),
                            )
                        })
                        .child(div().min_w_0().truncate().child(name))
                        .on_click(cx.listener(move |s, _, _, cx| {
                            if !browse {
                                s.load_workspace("patch", path.clone(), cx)
                            } else if folder {
                                s.load_workspace("browse", path.clone(), cx)
                            } else {
                                cx.reveal_path(path.as_ref())
                            }
                        })),
                );
            }
        }
        content
    }
}
