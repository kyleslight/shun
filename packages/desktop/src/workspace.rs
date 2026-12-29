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
            && (self.ui.project["review"] == true || self.ui.project["files"] == true
                || self.current().is_some_and(|t| t["workspace"].as_str().is_some_and(|v| !v.is_empty()))
                || (self.selected.is_empty() && !self.ui.workspace.is_empty()))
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
        if key == "browser-preview" {
            let data = &self.ui.data;
            content = content.gap(px(9.)).child(
                row("reload-preview")
                    .child("Browser Preview")
                    .child(div().flex_1())
                    .child(theme::tr("Reload", "重新加载"))
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.load_workspace("browser-preview", String::new(), cx)
                    })),
            );
            if self.ui.failed {
                return content.child(theme::tr("Could not open the page.", "无法打开页面。"));
            }
            if data.is_null() {
                return content.child(theme::tr("Loading…", "加载中…"));
            }
            content = content.child(div().truncate().child(field(data, "title")));
            if let Some(shot) = &self.panels.browser_frame {
                content = content.child(
                    img(shot.clone())
                        .w_full()
                        .h(px(235.))
                        .object_fit(ObjectFit::Contain),
                );
            }
            for (k, label) in [
                ("console", theme::tr("Console", "控制台")),
                ("network", theme::tr("Network", "网络")),
            ] {
                content = content.child(div().font_weight(FontWeight::SEMIBOLD).child(label));
                let mut count = 0;
                for event in data[k].as_array().into_iter().flatten().take(30) {
                    let line = if k == "network" && event["url"].is_string() {
                        format!("{}  {}", event["status"], field(event, "url"))
                    } else if event["error"].is_string() {
                        field(event, "error")
                    } else {
                        event.to_string()
                    };
                    content = content.child(div().truncate().child(line));
                    count += 1;
                }
                if count == 0 {
                    content = content.child("—");
                }
            }
            return content;
        }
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
                        .font_family(crate::theme::mono())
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

impl Desktop {
    pub fn plugin_toolbar(&self, width: f32, cx: &Context<Self>) -> Div {
        let mut bar = div()
            .flex()
            .items_center()
            .h(px(42.))
            .px(px(7.))
            .gap(px(2.))
            .bg(theme::color(0x181818));
        for (cmd, icon, size) in [
            ("back", icon!("wb-back", 14.), -1.),
            ("forward", icon!("wb-forward", 14.), -1.),
            ("refresh", icon!("wb-refresh", 14.), -1.),
            ("desktop", icon!("wb-desktop", 14.), 0.),
            ("tablet", icon!("wb-tablet", 14.), 768.),
            ("phone", icon!("wb-phone", 14.), 390.),
            ("debug", icon!("wb-debug", 14.), -1.),
            (
                "full",
                if self.panels.full {
                    icon!("wb-fullscreenExit", 14.)
                } else {
                    icon!("wb-fullscreen", 14.)
                },
                -1.,
            ),
        ] {
            if cmd == "desktop" {
                if let Some(input) = &self.panels.address {
                    bar = bar.child(
                        div()
                            .flex()
                            .items_center()
                            .flex_1()
                            .min_w_0()
                            .rounded(px(8.))
                            .border_1()
                            .border_color(theme::color(0x393939))
                            .bg(theme::color(0x202020))
                            .h(px(30.))
                            .mx(px(6.))
                            .pl(px(10.))
                            .child(div().min_w_0().flex_1().child(input.clone()))
                            .child(
                                chrome::button("go", 26.)
                                    .child(icon!("wb-go", 14.))
                                    .on_click(cx.listener(|s, _, _, cx| {
                                        if let Some(i) = &s.panels.address {
                                            s.panels.navigation =
                                                format!("go:{}", i.read(cx).content.trim());
                                            cx.notify()
                                        }
                                    })),
                            )
                            .child(
                                chrome::button("external", 26.)
                                    .child(icon!("wb-external", 14.))
                                    .on_click(cx.listener(|s, _, _, cx| {
                                        if s.panels.url.starts_with("http://")
                                            || s.panels.url.starts_with("https://")
                                        {
                                            cx.open_url(&s.panels.url)
                                        }
                                    })),
                            ),
                    );
                }
            }
            bar = bar.child(
                chrome::button(cmd, 30.)
                    .when(
                        size == self.panels.device || cmd == "debug" && self.panels.debug,
                        |d| {
                            d.bg(theme::color(0x222732))
                                .text_color(theme::color(0x91b4ef))
                        },
                    )
                    .child(icon)
                    .on_click(cx.listener(move |s, _, _, cx| {
                        match cmd {
                            "full" => s.panels.full = !s.panels.full,
                            "debug" => s.panels.debug = !s.panels.debug,
                            _ if size >= 0. => s.panels.device = size,
                            _ => s.panels.navigation = cmd.to_owned(),
                        };
                        cx.notify()
                    })),
            );
        }
        div()
            .w(px(width))
            .h_full()
            .flex_none()
            .border_l_1()
            .border_color(theme::color(0x323232))
            .bg(theme::color(0x141414))
            .text_color(theme::color(0xaaaaaa))
            .when(self.panels.full, |d| d.absolute().inset_0().occlude())
            .child(self.plugin_header("Browser Preview", icon!("monitor", 13.), cx))
            .child(bar)
    }
}
