use super::*;
use chrome::button;
use std::time::Duration;

#[derive(Default, PartialEq)]
pub struct Shortcut {
    pub status: i32,
    label: String,
}
pub enum CaptureAction {
    Load,
    Record,
    Clear,
    Cancel,
    Poll,
}
impl Shortcut {
    pub fn reading(&self) -> bool {
        matches!(self.status, 1 | 2)
    }
    pub fn update(action: CaptureAction) -> Self {
        #[cfg(not(target_os = "macos"))]
        let _ = action;
        #[cfg(target_os = "macos")]
        if std::env::var_os("SHUN_TEST_TRANSPORT").is_none()
            && !std::env::args().any(|a| a == "--probe")
        {
            unsafe extern "C" {
                fn shun_capture_key(
                    action: i32,
                    chinese: bool,
                    accent: u32,
                    light: bool,
                    buffer: *mut u8,
                    capacity: usize,
                ) -> i32;
            }
            let mut bytes = [0u8; 128];
            // The main-thread call writes a bounded, NUL-terminated UTF-8 label.
            let status = unsafe {
                shun_capture_key(
                    action as i32,
                    theme::tr("en", "zh") == "zh",
                    theme::accent(),
                    theme::light(),
                    bytes.as_mut_ptr(),
                    bytes.len(),
                )
            };
            let label = std::ffi::CStr::from_bytes_until_nul(&bytes)
                .unwrap()
                .to_string_lossy()
                .into_owned();
            return Self { status, label };
        }
        Self {
            status: 0,
            label: "⇧ ⌘ 2".into(),
        }
    }
}
#[derive(Default)]
pub struct Preferences {
    pub catalog: Value,
    pub more: bool,
    pub api: String,
    pub dropdown: &'static str,
    pub slider: Option<Bounds<Pixels>>,
    pub values: Value,
    pub publisher: Value,
    pub unbind: bool,
    pub page: &'static str,
    pub connection: String,
    pub form: Vec<Entity<TextInput>>,
    pub secret: Option<String>,
    pub detail: String,
    pub probe: Option<(String, String, Value)>,
    pub discovered: Value,
    pub fetching: bool,
    pub discovery_error: Option<&'static str>,
    pub generation: u64,
}
fn deployment_count(c: &Value) -> String {
    let n = c["deployments"].as_array().map_or(0, Vec::len);
    format!(
        "{n}{}",
        theme::tr(
            if n == 1 {
                " deployment"
            } else {
                " deployments"
            },
            " 个部署"
        )
    )
}
fn provider_mark(c: &Value) -> Div {
    let data: Option<&[u8]> = match c["logo"].as_str().unwrap_or("") {
        "amazon-bedrock" => Some(include_bytes!(
            "../../../src/renderer/src/assets/provider-logos/amazon-bedrock.svg"
        )),
        "anthropic" => Some(include_bytes!(
            "../../../src/renderer/src/assets/provider-logos/anthropic.svg"
        )),
        "azure" => Some(include_bytes!(
            "../../../src/renderer/src/assets/provider-logos/azure.svg"
        )),
        "deepseek" => Some(include_bytes!(
            "../../../src/renderer/src/assets/provider-logos/deepseek.svg"
        )),
        "google" => Some(include_bytes!(
            "../../../src/renderer/src/assets/provider-logos/google.svg"
        )),
        "groq" => Some(include_bytes!(
            "../../../src/renderer/src/assets/provider-logos/groq.svg"
        )),
        "llamacpp" => Some(include_bytes!(
            "../../../src/renderer/src/assets/provider-logos/llamacpp.svg"
        )),
        "lmstudio" => Some(include_bytes!(
            "../../../src/renderer/src/assets/provider-logos/lmstudio.svg"
        )),
        "minimax" => Some(include_bytes!(
            "../../../src/renderer/src/assets/provider-logos/minimax.svg"
        )),
        "moonshotai" => Some(include_bytes!(
            "../../../src/renderer/src/assets/provider-logos/moonshotai.svg"
        )),
        "nvidia" => Some(include_bytes!(
            "../../../src/renderer/src/assets/provider-logos/nvidia.svg"
        )),
        "ollama-cloud" => Some(include_bytes!(
            "../../../src/renderer/src/assets/provider-logos/ollama-cloud.svg"
        )),
        "ollama" => Some(include_bytes!(
            "../../../src/renderer/src/assets/provider-logos/ollama.svg"
        )),
        "openai" => Some(include_bytes!(
            "../../../src/renderer/src/assets/provider-logos/openai.svg"
        )),
        "openrouter" => Some(include_bytes!(
            "../../../src/renderer/src/assets/provider-logos/openrouter.svg"
        )),
        "vllm" => Some(include_bytes!(
            "../../../src/renderer/src/assets/provider-logos/vllm.svg"
        )),
        "volcengine-coding-plan" => Some(include_bytes!(
            "../../../src/renderer/src/assets/provider-logos/volcengine-coding-plan.svg"
        )),
        "volcengine" => Some(include_bytes!(
            "../../../src/renderer/src/assets/provider-logos/volcengine.svg"
        )),
        "xai" => Some(include_bytes!(
            "../../../src/renderer/src/assets/provider-logos/xai.svg"
        )),
        "xiaomi" => Some(include_bytes!(
            "../../../src/renderer/src/assets/provider-logos/xiaomi.svg"
        )),
        "zai" => Some(include_bytes!(
            "../../../src/renderer/src/assets/provider-logos/zai.svg"
        )),
        _ => None,
    };
    let mark = div()
        .size(px(25.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .border_1()
        .border_color(theme::color(0x292929))
        .rounded(px(7.))
        .text_color(theme::color(0x929292));
    match data {
        Some(bytes) => mark.child(
            svg()
                .data(bytes)
                .size(px(16.))
                .text_color(theme::color(0x929292)),
        ),
        None => mark.child(field(c, "name").chars().take(1).collect::<String>()),
    }
}
fn plugin_mark(item: &Value) -> Div {
    let frame = div()
        .flex_none()
        .size(px(36.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(9.))
        .border_1()
        .border_color(theme::color(0x313131))
        .bg(theme::color(0x191919));
    let asset = &item["asset"];
    if let Some(data) = asset["svg"].as_str() {
        return frame.child(
            img(Arc::new(Image::from_bytes(
                ImageFormat::Svg,
                data.as_bytes().to_vec(),
            )))
            .size(px(24.)),
        );
    }
    if let Some(data) = asset["bytes"].as_array() {
        let format = match asset["format"].as_str() {
            Some("webp") => ImageFormat::Webp,
            Some("jpeg" | "jpg") => ImageFormat::Jpeg,
            Some("gif") => ImageFormat::Gif,
            _ => ImageFormat::Png,
        };
        return frame.child(
            img(Arc::new(Image::from_bytes(
                format,
                data.iter()
                    .filter_map(Value::as_u64)
                    .map(|x| x as u8)
                    .collect(),
            )))
            .size(px(24.))
            .object_fit(ObjectFit::Contain),
        );
    }
    macro_rules! logo {
        ($key:literal) => {
            include_bytes!(concat!("../icons/plugin-", $key, ".svg"))
        };
    }
    let (data, w, h): (&[u8], f32, f32) = match item["icon"].as_str().unwrap_or("") {
        "github" => (logo!("github"), 20., 20.),
        "desktop" => (logo!("desktop"), 20., 20.),
        "render" => (logo!("render"), 21., 21.),
        "godot" => (logo!("godot"), 23., 23.),
        "chrome" => (logo!("chrome"), 22., 22.),
        "ios" => (logo!("ios"), 24., 24.),
        "figma" => (logo!("figma"), 15., 23.),
        "gmail" => (logo!("gmail"), 22., 18.),
        "cloudflare" => (logo!("cloudflare"), 23., 15.),
        "git" => return frame.child(icon!("git-branch", 20.)),
        _ => return frame.child(icon!("puzzle", 20.)),
    };
    if matches!(
        item["icon"].as_str(),
        Some("github" | "desktop" | "render" | "godot")
    ) {
        let color = match item["icon"].as_str() {
            Some("godot") => rgb(0x478cbf),
            Some("render") => theme::color(0xe8e8e8),
            _ => theme::color(0xcbcbcb),
        };
        return frame.child(svg().data(data).text_color(color).size(px(w)));
    }
    frame.child(
        img(Arc::new(Image::from_bytes(ImageFormat::Svg, data.to_vec())))
            .w(px(w))
            .h(px(h))
            .object_fit(ObjectFit::Contain),
    )
}

fn title(label: &'static str) -> Div {
    div()
        .text_size(px(20.))
        .line_height(px(27.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(theme::label(label))
}
fn caption(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(12.))
        .text_color(crate::theme::color(0x929292))
        .child(text.into())
}
fn boxed() -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .p(px(12.))
        .border_1()
        .border_color(crate::theme::color(0x303030))
        .bg(crate::theme::color(0x191919))
        .rounded(px(12.))
}
fn control(id: impl Into<ElementId>, label: &'static str) -> Stateful<Div> {
    row(id)
        .text_size(px(12.))
        .h(px(30.))
        .bg(crate::theme::color(0x262626))
        .child(theme::label(label))
}

fn setting_line(title: &'static str) -> Div {
    let (symbol, detail) = match title {
        "Theme" => (
            icon!("palette", 17.).into_any_element(),
            theme::tr(
                "Mermaid diagrams switch with the interface.",
                "Mermaid 图表随界面切换。",
            ),
        ),
        "Language" => (
            icon!("languages", 17.).into_any_element(),
            theme::tr(
                "Task output still follows the user.",
                "任务输出仍跟随用户语言。",
            ),
        ),
        "Send during a reply" => (
            icon!("arrow-up", 17.).into_any_element(),
            theme::tr(
                "Command/Ctrl + Enter always queues the message.",
                "⌘ / Ctrl + Enter 始终排队发送。",
            ),
        ),
        "Accent" => (
            div()
                .rounded_full()
                .size(px(17.))
                .bg(rgb(theme::accent()))
                .into_any_element(),
            theme::tr(
                "Shared by selection, progress, context, and diagrams.",
                "统一用于选中、进度、上下文与图表。",
            ),
        ),
        "Working style" => (
            div().into_any_element(),
            theme::tr(
                "Explicitly controls how quickly the agent moves from evidence to a small verified change.",
                "控制智能体从收集证据到做出小步改动并验证的速度。",
            ),
        ),
        "Reasoning effort" => (
            div().into_any_element(),
            theme::tr(
                "Thinking depth for reasoning models. Applies to the next run.",
                "推理模型的思考深度，在下一次运行时生效。",
            ),
        ),
        _ => (div().into_any_element(), ""),
    };
    let generation = matches!(title, "Working style" | "Reasoning effort");
    div()
        .flex()
        .items_center()
        .min_h(px(76.))
        .py(px(13.))
        .px(px(16.))
        .gap(px(24.))
        .when(title != "Send during a reply", |d| {
            d.border_t_1().border_color(theme::color(0x292929))
        })
        .when(generation, |d| {
            d.px(px(0.))
                .mt(px(18.))
                .pt(px(16.))
                .pb(px(0.))
                .min_h(px(48.))
        })
        .child(
            div()
                .w(relative(0.41))
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(10.))
                .when(!generation, |d| d.child(symbol))
                .child(
                    div()
                        .flex_1()
                        .text_size(px(if generation { 11. } else { 12. }))
                        .font_weight(FontWeight(560.))
                        .child(theme::label(title))
                        .child(
                            caption(detail)
                                .font_weight(FontWeight::NORMAL)
                                .mt(px(2.))
                                .text_size(px(if generation { 9.5 } else { 10. }))
                                .line_height(px(14.)),
                        ),
                ),
        )
}
fn entry(input: Entity<TextInput>) -> Div {
    let field = div();
    #[cfg(windows)]
    let field = {
        let editor = input.clone();
        field.cursor_text().on_mouse_down(MouseButton::Left, move |_, w, cx| {
            editor.focus_handle(cx).focus(w, cx);
            crate::windows_input::show_keyboard(w);
            cx.stop_propagation();
        })
    };
    field
        .flex_1()
        .min_w_0()
        .h(px(35.))
        .px(px(9.))
        .py(px(6.))
        .rounded(px(7.))
        .bg(crate::theme::color(0x191919))
        .border_1()
        .border_color(crate::theme::color(0x2b2b2b))
        .child(input)
}
impl Desktop {
    pub fn release_page(&mut self) {
        self.panels = Default::default();
        if self.ui.panel == "pair" {
            self.ui.data = Value::Null;
        }
        if self.ui.panel == "plugins" {
            self.request("hub-close")
        }
        self.prefs = Preferences {
            generation: self.prefs.generation.wrapping_add(1),
            ..Default::default()
        };
    }
    pub fn show_page(&mut self, key: &'static str, w: &mut Window, cx: &mut Context<Self>) {
        self.release_page();
        self.ui.data = Value::Null;
        self.ui.failed = false;
        self.ui.saving = false;
        self.ui.panel = key;
        self.panel_focus.focus(w, cx);
        match key {
            "plugins" | "skills" => {
                let search = editor(
                    cx,
                    if key == "plugins" {
                        "Search plugins"
                    } else {
                        "Search skills"
                    },
                    false,
                );
                cx.observe(&search, |_, _, cx| cx.notify()).detach();
                self.prefs.form.push(search);
                self.request(key)
            }
            "settings" => {
                self.prefs.page = "providers";
                self.request("model");
                self.panel_request(json!({"op":"preferences","text":"read"}), cx)
            }
            _ => {}
        }
        cx.notify()
    }
    pub fn hub_response(&mut self, mut response: Value, cx: &mut Context<Self>) {
        if self.ui.panel != "plugins" {
            return;
        }
        self.ui.failed = response.is_null();
        if self.ui.failed {
            return;
        }
        let generation = self.prefs.generation;
        let revision = response["revision"].take();
        if response["entries"].is_array() {
            self.ui.data = response["entries"].take()
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(750))
                .await;
            let _ = this.update(cx, |s, _| {
                if s.ui.panel == "plugins" && s.prefs.generation == generation {
                    let _ = s.tx.send(json!({"op":"plugins","target":revision}));
                }
            });
        })
        .detach()
    }
    pub fn hub(&self, cx: &Context<Self>) -> Div {
        let skills = self.ui.panel == "skills";
        let mut header = div()
            .flex()
            .items_center()
            .flex_none()
            .h(px(48.))
            .px(px(22.))
            .gap(px(10.))
            .border_b_1()
            .border_color(crate::theme::color(0x292929))
            .when(!self.sidebar, |d| {
                d.pl(px(84.)).child(
                    button("show-side", 28.)
                        .child(icon!("panel-left-open", 16.))
                        .on_click(cx.listener(|s, _, w, cx| s.toggle_sidebar(w, cx))),
                )
            });
        for (key, label) in [("plugins", "Plugins"), ("skills", "Skills")] {
            header = header.child(
                row(key)
                    .h_full()
                    .text_size(px(13.))
                    .child(theme::label(label))
                    .rounded_none()
                    .when(key == self.ui.panel, |r| {
                        r.text_color(crate::theme::color(0xededed))
                            .border_b_2()
                            .border_color(crate::theme::color(0xededed))
                    })
                    .on_click(cx.listener(move |s, _, w, cx| s.show_page(key, w, cx))),
            )
        }
        header = header
            .child(div().flex_1())
            .when(skills, |d| {
                d.child(
                    control("install", "Install skill").on_click(cx.listener(|s, _, w, cx| {
                        s.prefs.page = "install";
                        s.edit.update(cx, |e, cx| e.reset(w, cx));
                        s.edit.focus_handle(cx).focus(w, cx);
                        cx.notify()
                    })),
                )
            })
            .child(
                button("hub-close", 28.)
                    .child(icon!("x", 16.))
                    .on_click(cx.listener(|s, _, w, cx| s.close_panel(w, cx))),
            );
        let filter = self.prefs.form[0].clone();
        let query = filter.read(cx).content.trim().to_lowercase();
        let mut content=div().w_full().max_w(px(828.)).mx_auto().px(px(24.)).pt(px(52.)).pb(px(100.)).flex().flex_col().gap(px(12.))
            .child(title(if skills{"Skills"}else{"Plugins"}).text_size(px(27.)))
            .child(caption(theme::label(if skills{"Agent Skills use the open SKILL.md format and load progressively only when relevant."}else{"Everything you can add to Shun, and everything already here."})))
            .child(div().flex().items_center().h(px(38.)).rounded_full().px(px(12.)).border_1().border_color(crate::theme::color(0x333333)).gap(px(8.)).child(icon!("search",15.)).child(div().flex_1().child(filter)));
        if self.prefs.page == "install" {
            content = content.child(
                boxed()
                    .child(theme::tr("Skill source", "技能来源"))
                    .child(self.edit.clone())
                    .child(control("confirm-install", "Install").on_click(cx.listener(
                        |s, _, _, cx| {
                            let source = s.edit.read(cx).content.trim();
                            if !source.is_empty() && !s.ui.saving {
                                s.ui.saving = true;
                                let _ = s.tx.send(json!({"op":"install-skill","text":source}));
                                cx.notify()
                            }
                        },
                    ))),
            )
        }
        if self.ui.failed {
            content = content.child(theme::label("Unable to complete this action."))
        }
        for installed in [true, false] {
            let mut count = 0;
            let mut grid = div().grid().grid_cols(2).gap_x(px(12.)).gap_y(px(8.));
            for (i, item) in self.ui.data.as_array().into_iter().flatten().enumerate() {
                let name = field(item, "name");
                let desc = field(item, "description");
                if installed != (skills || item["installed"] == true)
                    || !format!("{name} {desc}").to_lowercase().contains(&query)
                {
                    continue;
                }
                count += 1;
                let id = field(item, "id");
                let target = id.clone();
                let enabled = item["enabled"] == true;
                let expanded = self.prefs.detail == id;
                let mut card=div().flex().flex_col().justify_center().min_w_0().min_h(px(64.)).p(px(8.)).rounded(px(9.)).bg(theme::color(0x191919)).id(("package",i)).cursor_pointer().hover(|d|d.bg(theme::color(0x212121)))
                    .child(div().flex().items_center().gap(px(9.)).child(div().w(px(38.)).flex_none().child(plugin_mark(item)))
                    .child(div().flex_1().min_w_0().child(div().text_size(px(12.)).line_height(px(18.)).font_weight(FontWeight(560.)).truncate().child(name))
                      .child(caption(desc).text_size(px(10.)).line_height(px(15.)).mt(px(2.)).when(!expanded,|d|d.truncate())))
                    .when(skills,|r|r.child(control(("toggle",i),if enabled{"On"}else{"Off"}).on_click(cx.listener(move|s,_,_,cx|{
                            cx.stop_propagation();
                            let _=s.tx.send(json!({"op":"toggle-skill","target":target,"enabled":!enabled}));
                        }))))
                    .when(!skills && installed,|r|r.child(caption(theme::label(if enabled{"Enabled"}else{"Disabled"})).text_size(px(11.)))))
                    .on_click(cx.listener(move|s,_,_,cx|{s.prefs.detail=if expanded{String::new()}else{id.clone()};cx.notify()}));
                if expanded {
                    if let Some(version) = item["version"].as_str() {
                        card = card.child(caption(format!(
                            "{} {version}",
                            theme::tr("Version", "版本")
                        )))
                    }
                    for reason in item["permissions"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                    {
                        card = card.child(caption(reason.to_owned()))
                    }
                }
                grid = grid.child(card)
            }
            if count > 0 {
                content = content
                    .child(div().mt(px(18.)).child(theme::label(if installed {
                        "Installed"
                    } else {
                        "Available"
                    })))
                    .child(grid)
            }
        }
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .track_focus(&self.panel_focus)
            .child(header)
            .child(
                div()
                    .id("hub-list")
                    .flex_1()
                    .overflow_y_scroll()
                    .child(content),
            )
    }
    pub fn preference(
        &self,
        key: &'static str,
        title: &'static str,
        choices: &[(&'static str, &'static str)],
        cx: &Context<Self>,
    ) -> Div {
        let mut bar = div()
            .flex()
            .gap(px(2.))
            .rounded(px(8.))
            .flex_1()
            .min_w_0()
            .p(px(3.));
        for &(value, name) in choices {
            bar=bar.child(row(value).flex_1().min_w_0().justify_center().h(px(30.)).text_size(px(11.)).when(self.prefs.values[key]==value,|d|d.bg(crate::theme::color(0x353535)).text_color(crate::theme::color(0xeeeeee))).child(theme::label(name)).on_click(cx.listener(move|s,_,_,cx|s.panel_request(json!({"op":"preferences","text":"set","target":{"key":key,"value":value}}),cx))));
        }
        setting_line(title).child(bar.id(key))
    }
    fn edit_values(
        &mut self,
        page: &'static str,
        fields: Vec<String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.prefs.page = page;
        self.prefs.secret = None;
        self.prefs.form = fields
            .into_iter()
            .map(|v| {
                let input = editor(cx, "", false);
                input.update(cx, |d, cx| d.set_content(v, w, cx));
                input
            })
            .collect();
        self.prefs.form[0].focus_handle(cx).focus(w, cx);
        cx.notify()
    }
    fn publisher_form(&self, cx: &Context<Self>) -> Div {
        let p = &self.prefs.publisher;
        let mut card = boxed();
        if p["identity"].is_object() {
            let identity = &p["identity"];
            let confirm = self.prefs.unbind;
            let identity_line = div()
                .flex()
                .items_center()
                .gap(px(12.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .truncate()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(field(identity, "email")),
                        )
                        .child(caption(format!(
                            "{} {} · {}",
                            theme::tr("publishes as", "发布为"),
                            field(identity, "handle"),
                            field(identity, "domain")
                        ))),
                )
                .when(confirm, |d| {
                    d.child(control("cancel-unbind", "Cancel").on_click(cx.listener(
                        |s, _, _, cx| {
                            s.prefs.unbind = false;
                            cx.notify()
                        },
                    )))
                })
                .child(
                    control("unbind", if confirm { "Confirm unbind" } else { "Unbind" })
                        .text_color(rgb(0xe28181))
                        .on_click(cx.listener(move |s, _, _, cx| {
                            if confirm {
                                s.panel_request(json!({"op":"publisher","text":"unbind"}), cx)
                            } else {
                                s.prefs.unbind = true;
                                cx.notify()
                            }
                        })),
                );
            card=card.p(px(18.)).gap(px(14.)).child(identity_line).child(caption(theme::tr("Unbinding revokes this computer’s key. Published versions remain available. Verify the same email to publish again.","解绑会吊销本机密钥。已发布的版本仍可安装，重新验证同一邮箱即可恢复发布。")));
        } else if self.prefs.form.len() == 2 {
            let verify = p["challengeId"].is_string();
            card=card.child(caption(theme::label("Email"))).child(entry(self.prefs.form[0].clone()))
                .when(verify,|d|d.child(caption(theme::label("Code"))).child(entry(self.prefs.form[1].clone())))
                .child(div().flex().justify_end().child(control("verify",if verify{"Verify"}else{"Send code"}).on_click(cx.listener(move|s,_,_,cx|{
                    let email=s.prefs.form[0].read(cx).content.trim().to_owned();
                    let code=s.prefs.form[1].read(cx).content.trim().to_owned();
                    s.panel_request(json!({"op":"publisher","text":if verify{"verify"}else{"request"},"target":{"email":email,"code":code,"challengeId":s.prefs.publisher["challengeId"]}}),cx)
                }))));
        }
        card
    }
    pub fn settings(&self, w: &Window, cx: &Context<Self>) -> impl IntoElement {
        let width = f32::from(w.viewport_size().width);
        let stacked = width < 900.;
        let narrow = width < 660.;
        let page = self.prefs.page;
        let defaults = page == "model";
        let section = match page {
            "model" | "appearance" | "agent" | "shortcuts" | "publisher" => page,
            _ => "providers",
        };
        let (heading, description) = match page {
            "catalog" | "add" => (theme::label("Add provider"), ""),
            "deployment" => (theme::tr("Edit deployment", "编辑部署"), ""),
            "connection" => (theme::label("Provider connection"), ""),
            "model" => (
                theme::label("Model defaults"),
                "Choose the deployment used by new requests and set its runtime behavior.",
            ),
            "appearance" => (
                theme::label("Appearance"),
                "Language, interface theme, and one shared accent color.",
            ),
            "shortcuts" => (
                theme::tr("Shortcuts", "快捷键"),
                theme::tr(
                    "Global shortcuts work while Shun is open, even in other apps.",
                    "Shun 运行时，在其他应用中也能使用全局快捷键。",
                ),
            ),
            "agent" => (
                theme::label("Agent runtime"),
                "Direct local tool execution.",
            ),
            "publisher" => (
                theme::label("Publisher identity"),
                "Who plugins are published as. Verified once with an email code, then remembered on this computer.",
            ),
            _ => (
                theme::label("Providers & deployments"),
                "Define connections and each model deployment's context and output limits.",
            ),
        };
        let mut nav = div()
            .w(px(if narrow { 146. } else { 188. }))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(2.))
            .px(px(12.))
            .pt(px(20.))
            .bg(theme::color(0x191919))
            .border_r_1()
            .border_color(theme::color(0x292929));
        for (key, label, icon) in [
            ("providers", theme::label("Providers"), icon!("server", 16.)),
            ("model", theme::label("Model defaults"), icon!("cpu", 16.)),
            (
                "appearance",
                theme::label("Appearance"),
                icon!("palette", 16.),
            ),
            (
                "agent",
                theme::label("Agent"),
                icon!("sliders-horizontal", 16.),
            ),
            #[cfg(target_os = "macos")]
            (
                "shortcuts",
                theme::tr("Shortcuts", "快捷键"),
                icon!("keyboard", 16.),
            ),
            (
                "publisher",
                theme::label("Publisher identity"),
                icon!("upload", 16.),
            ),
        ] {
            if matches!(key, "providers" | "appearance" | "publisher") {
                nav = nav.child(
                    div()
                        .child(theme::label(match key {
                            "providers" => "MODELS",
                            "appearance" => "PREFERENCES",
                            _ => "PUBLISHING",
                        }))
                        .text_size(px(9.))
                        .font_weight(FontWeight(650.))
                        .text_color(theme::color(0x808080))
                        .ml(px(9.))
                        .when(key != "providers", |d| d.mt(px(15.)))
                        .mb(px(5.)),
                )
            }
            nav = nav.child(
                row(key)
                    .when(narrow, |d| d.px(px(4.)).gap(px(6.)))
                    .font_weight(FontWeight(470.))
                    .h(px(35.))
                    .text_size(px(12.))
                    .child(icon)
                    .child(div().min_w_0().child(label))
                    .when(section == key, |r| {
                        r.bg(crate::theme::color(0x292929))
                            .text_color(crate::theme::color(0xeeeeee))
                    })
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.prefs.page = key;
                        s.prefs.dropdown = "";
                        s.prefs.secret = None;
                        s.prefs.form.clear();
                        if key == "publisher" {
                            s.prefs.form = vec![
                                editor(cx, "you@example.com", false),
                                editor(cx, "000000", false),
                            ];
                            s.prefs.unbind = false;
                            s.panel_request(json!({"op":"publisher","text":"status"}), cx);
                        }
                        s.ui.failed = false;
                        cx.notify()
                    })),
            );
        }
        let mut body = div()
            .id("settings-content")
            .flex_1()
            .min_w_0()
            .overflow_y_scroll()
            .px(px(if stacked { 16. } else { 36. }))
            .pt(px(30.))
            .pb(px(72.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        title(heading)
                            .min_w_0()
                            .text_size(px(if narrow { 17. } else { 21. }))
                            .font_weight(FontWeight(610.)),
                    )
                    .when(page == "providers", |d| {
                        d.child(control("add", "Add provider").on_click(cx.listener(
                            |s, _, _, cx| {
                                s.prefs.page = "catalog";
                                s.ui.failed = false;
                                s.request("catalog");
                                cx.notify()
                            },
                        )))
                    }),
            )
            .child(
                caption(theme::label(description))
                    .text_size(px(11.))
                    .mt(px(5.))
                    .mb(px(22.)),
            );
        if self.ui.failed {
            body = body.child(theme::label("Unable to complete this action."))
        }
        if defaults {
            body = body.child(self.defaults_panel(cx))
        } else if page == "shortcuts" {
            let reading = self.shortcut.reading();
            let label = match (reading, self.shortcut.label.is_empty()) {
                (true, true) => theme::tr("Press shortcut…", "请按下快捷键…").to_string(),
                (false, true) => theme::tr("Record shortcut", "录入快捷键").to_string(),
                _ => self.shortcut.label.clone(),
            };
            let record = row("record-capture")
                .justify_center()
                .min_w(px(120.))
                .h(px(30.))
                .text_size(px(13.))
                .bg(theme::color(0x262626))
                .text_color(theme::color(0xeeeeee))
                .border_1()
                .border_color(if reading {
                    rgb(theme::accent())
                } else {
                    theme::color(0x353535)
                })
                .child(label)
                .on_click(cx.listener(move |s, _, _, cx| {
                    if reading {
                        s.shortcut = Shortcut::update(CaptureAction::Cancel);
                    } else {
                        s.shortcut = Shortcut::update(CaptureAction::Record);
                        cx.spawn(async move |this, cx| {
                            loop {
                                cx.background_executor()
                                    .timer(Duration::from_millis(33))
                                    .await;
                                if !this
                                    .update(cx, |s, cx| {
                                        if !s.shortcut.reading() {
                                            return false;
                                        }
                                        let next = Shortcut::update(CaptureAction::Poll);
                                        if next != s.shortcut {
                                            s.shortcut = next;
                                            cx.notify()
                                        }
                                        s.shortcut.reading()
                                    })
                                    .unwrap_or(false)
                                {
                                    break;
                                }
                            }
                        })
                        .detach();
                    }
                    cx.notify()
                }));
            let keys = div().flex().items_center().gap(px(6.)).child(record).when(
                !reading && !self.shortcut.label.is_empty(),
                |d| {
                    d.child(
                        button("clear-capture", 26.)
                            .child(icon!("x", 14.))
                            .on_click(cx.listener(|s, _, _, cx| {
                                s.shortcut = Shortcut::update(CaptureAction::Clear);
                                cx.notify()
                            })),
                    )
                },
            );
            let hint = match self.shortcut.status {
                1 => theme::tr(
                    "Esc to cancel · Delete to clear",
                    "按 Esc 取消，按 Delete 清除",
                ),
                2 => theme::tr(
                    "Include ⌘, ⌥ or ⌃, or use a function key.",
                    "请搭配 ⌘、⌥ 或 ⌃，也可以单独使用功能键。",
                ),
                3 => theme::tr(
                    "Shortcut unavailable. Choose another combination.",
                    "该快捷键不可用，请选择其他组合。",
                ),
                _ => theme::tr(
                    "Select an area, mark it up, then press Return to copy.",
                    "框选并标注后，按回车复制。",
                ),
            };
            body =
                body.child(
                    boxed()
                        .p(px(16.))
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap(px(12.))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(3.))
                                .child(
                                    div()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_size(px(14.))
                                        .child(theme::tr("Screenshot", "截图")),
                                )
                                .child(caption(hint).when(self.shortcut.status >= 2, |d| {
                                    d.text_color(rgb(0xeb736c))
                                })),
                        )
                        .child(keys),
                );
        } else if page == "appearance" {
            let appearance = div()
                .rounded(px(11.))
                .bg(theme::color(0x1b1b1b))
                .child(self.preference(
                    "sendWhileRunning",
                    "Send during a reply",
                    &[("interrupt", "Send now"), ("queue", "Queue")],
                    cx,
                ))
                .child(self.preference(
                    "language",
                    "Language",
                    &[
                        ("system", "System"),
                        ("en", "English"),
                        ("zh-CN", "简体中文"),
                    ],
                    cx,
                ))
                .child(self.preference(
                    "theme",
                    "Theme",
                    &[("system", "System"), ("dark", "Dark"), ("light", "Light")],
                    cx,
                ));
            let mut accents = div().flex().flex_1().min_w_0().flex_wrap().gap(px(8.));
            for name in [
                "blue", "sky", "teal", "mint", "amber", "orange", "rose", "pink", "magenta",
                "violet",
            ] {
                if let Some(color) = self.prefs.values["accentPalette"][name]
                    .as_str()
                    .and_then(|v| u32::from_str_radix(v.trim_start_matches('#'), 16).ok())
                {
                    let selected = self.prefs.values["accent"] == name;
                    accents=accents.child(div().id(name).w(px(38.)).h(px(32.)).flex().items_center().justify_center().cursor_pointer().rounded(px(9.)).bg(theme::color(0x161616)).border_1()
                        .border_color(if selected{rgb(color)}else{theme::color(0x363636)})
                        .hover(move|d|d.border_color(rgb(color)))
                        .child(div().size(px(16.)).rounded_full().bg(rgb(color)))
                        .on_click(cx.listener(move|s,_,_,cx|s.panel_request(json!({"op":"preferences","text":"set","target":{"key":"accent","value":name}}),cx))))
                }
            }
            body = body.child(appearance.child(setting_line("Accent").child(accents)))
        } else if page == "agent" {
            body=body.child(boxed().child(theme::tr("Tools run automatically","工具自动运行")).child(caption(theme::label("A workspace sets the working directory. Absolute paths use your account permissions."))))
                .child(setting_line("Task portability").gap(px(6.)).child(control("import","Import").on_click(cx.listener(|s,_,_,cx|s.panel_request(json!({"op":"preferences","text":"import"}),cx))))
                .when(!self.selected.is_empty(),|d|d.child(control("export","Export current").on_click(cx.listener(|s,_,_,cx|s.panel_request(json!({"op":"preferences","text":"export","target":{"taskId":s.selected}}),cx))))))
                .child(caption(theme::label("Move messages and tool history. Uploaded file binaries stay on this device.")));
            #[cfg(target_os = "macos")]
            {
                body = body.child(setting_line("Shun Vault").child(
                    control("manage-vault", theme::tr("Manage", "管理")).on_click(cx.listener(|s, _, _, cx| {
                        let opened = std::env::current_exe().and_then(|exe| {
                            std::process::Command::new(exe.with_file_name("ShunVault"))
                                .arg("manage").env_clear().spawn()
                        });
                        match opened {
                            Ok(mut child) => { std::thread::spawn(move || { let _ = child.wait(); }); }
                            Err(_) => { s.ui.failed = true; cx.notify(); }
                        }
                    })),
                ));
            }
        } else if page == "publisher" {
            body = body.child(self.publisher_form(cx))
        } else if matches!(page, "connection" | "deployment") {
            let connection = page == "connection";
            let mut form = boxed();
            for (input, label) in self.prefs.form.iter().zip(if connection {
                ["Name", "Base URL"]
            } else {
                ["Context", "Max output"]
            }) {
                form = form
                    .child(caption(theme::label(label)))
                    .child(entry(input.clone()))
            }
            if connection {
                form = form.child(
                    control(
                        "paste",
                        if self.prefs.secret.is_some() {
                            "Discard replacement key"
                        } else {
                            "Paste new API key"
                        },
                    )
                    .on_click(cx.listener(|s, _, _, cx| {
                        if s.prefs.secret.take().is_none() {
                            s.prefs.secret = cx
                                .read_from_clipboard()
                                .and_then(|c| c.text())
                                .map(|v| v.trim().to_owned())
                                .filter(|v| !v.is_empty())
                        }
                        cx.notify()
                    })),
                )
            }
            form=form.child(div().flex().gap(px(8.)).child(control("cancel","Cancel").on_click(cx.listener(|s,_,_,cx|{s.prefs.page="providers";s.prefs.secret=None;s.prefs.form.clear();cx.notify()})))
            .child(control("save","Save").on_click(cx.listener(move|s,_,_,cx|{
                let a=s.prefs.form[0].read(cx).content.trim().to_owned();
                let b=s.prefs.form[1].read(cx).content.trim().to_owned();
                let target=if connection{json!({"id":s.prefs.connection,"name":a,"endpoint":b,"apiKey":s.prefs.secret.take()})}else{json!({"providerId":s.prefs.connection,"id":s.prefs.detail,"contextWindow":a,"maxOutputTokens":b})};
                s.panel_request(json!({"op":"preferences","text":page,"target":target}),cx)
            }))));
            body = body.child(form)
        } else if page == "catalog" {
            let mut entries = self.prefs.catalog.as_array().cloned().unwrap_or_default();
            for (name, logo, endpoint) in [
                ("Ollama", "ollama", "http://127.0.0.1:11434/v1"),
                ("LM Studio", "lmstudio", "http://127.0.0.1:1234/v1"),
                ("llama.cpp", "llamacpp", "http://127.0.0.1:8080/v1"),
                ("vLLM", "vllm", "http://127.0.0.1:8000/v1"),
                (theme::tr("Custom", "自定义"), "", ""),
            ] {
                entries.push(json!({"name":name,"logo":logo,"endpoint":endpoint,"group":"local"}));
            }
            for group in ["cloud", "more", "local"] {
                if group == "more" {
                    body = body.child(
                        row("more-providers")
                            .text_size(px(12.))
                            .child(theme::tr("More providers", "更多服务商"))
                            .child(icon!("chevron-down", 14.))
                            .on_click(cx.listener(|s, _, _, cx| {
                                s.prefs.more = !s.prefs.more;
                                cx.notify()
                            })),
                    );
                    if !self.prefs.more {
                        continue;
                    }
                } else {
                    body = body.child(
                        caption(if group == "cloud" {
                            theme::tr("Cloud providers", "云端服务商")
                        } else {
                            theme::tr("Local & custom", "本地与自定义")
                        })
                        .my(px(10.)),
                    );
                }
                let mut grid = div().grid().grid_cols(2).gap(px(8.));
                for (i, c) in entries
                    .iter()
                    .enumerate()
                    .filter(|(_, v)| v["group"] == group)
                {
                    let preset = c.clone();
                    grid = grid.child(
                        row(("preset", i))
                            .h(px(52.))
                            .border_1()
                            .border_color(theme::color(0x303030))
                            .bg(theme::color(0x191919))
                            .child(provider_mark(c))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(13.))
                                    .child(field(c, "name")),
                            )
                            .child(icon!("chevron-right", 14.))
                            .on_click(cx.listener(move |s, _, w, cx| {
                                s.prefs.api = field(&preset, "api");
                                s.edit_values(
                                    "add",
                                    vec![
                                        if field(&preset, "logo").is_empty() {
                                            String::new()
                                        } else {
                                            field(&preset, "name")
                                        },
                                        field(&preset, "endpoint"),
                                        field(&preset, "model"),
                                    ],
                                    w,
                                    cx,
                                );
                            })),
                    );
                }
                body = body.child(grid);
            }
            body = body.child(div().mt(px(16.)).flex().justify_end().child(
                control("cancel", "Cancel").on_click(cx.listener(|s, _, _, cx| {
                    s.prefs.page = "providers";
                    cx.notify()
                })),
            ));
        } else if page == "add" {
            let mut form = boxed().p(px(18.)).gap(px(10.));
            for (input, label) in self.prefs.form.iter().zip(["Name", "Base URL", "Model ID"]) {
                form = form
                    .child(caption(theme::label(label)))
                    .child(entry(input.clone()))
            }
            form=form.child(div().flex().items_center().gap(px(8.)).mt(px(8.))
                .child(control("key",if self.prefs.secret.is_some(){"Clear API key"}else{"Paste API key"}).on_click(cx.listener(|s,_,_,cx|{
                    if s.prefs.secret.take().is_none(){s.prefs.secret=cx.read_from_clipboard().and_then(|c|c.text()).map(|v|v.trim().to_owned())}
                    cx.notify()
                }))).child(control("cancel","Cancel").ml_auto().on_click(cx.listener(|s,_,_,cx|{s.prefs.secret=None;s.prefs.form.clear();s.prefs.page="catalog";cx.notify()})))
                .child(control("save","Add provider").bg(theme::color(0xeeeeee)).text_color(theme::color(0x141414)).hover(|r|r.text_color(theme::color(0x141414))).on_click(cx.listener(|s,_,_,cx|{
                    if s.ui.saving{return}
                    let v=s.prefs.form.iter().map(|i|i.read(cx).content.trim().to_owned()).collect::<Vec<_>>();
                    if v.iter().any(String::is_empty){s.ui.failed=true;cx.notify();return}
                    s.ui.saving=true;
                    let _=s.tx.send(json!({"op":"add-connection","target":{"name":v[0],"endpoint":v[1],"api":s.prefs.api,"apiKey":s.prefs.secret.take()},"model":v[2]}));cx.notify()
                }))));
            body = body.child(form)
        } else {
            let connections = self.ui.config["connections"]
                .as_array()
                .map_or(&[][..], Vec::as_slice);
            let selected = connections
                .iter()
                .find(|c| c["id"] == self.prefs.connection)
                .or_else(|| {
                    connections
                        .iter()
                        .find(|c| c["id"] == self.ui.config["providerId"])
                })
                .or_else(|| connections.first());
            let mut providers = div().flex().flex_none().when_else(stacked,
                |d| d.w_full().flex_wrap().gap(px(4.)),
                |d| d.flex_col().w(px(176.)),
            );
            for (i, c) in connections.iter().enumerate() {
                let id = field(c, "id");
                providers = providers.child(
                    row(("provider", i))
                        .when(stacked, |r| r.w(px(176.)).max_w_full())
                        .h(px(47.))
                        .px(px(7.))
                        .gap(px(6.))
                        .rounded(px(7.))
                        .child(provider_mark(c))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(px(12.))
                                        .line_height(px(17.))
                                        .child(field(c, "name")),
                                )
                                .child(
                                    caption(deployment_count(c))
                                        .text_size(px(10.))
                                        .line_height(px(14.)),
                                ),
                        )
                        .when(Some(c) == selected, |d| d.child(icon!("check", 14.)))
                        .when(Some(c) == selected, |r| r.bg(theme::color(0x262626)))
                        .on_click(cx.listener(move |s, _, _, cx| {
                            s.prefs.connection = id.clone();
                            s.prefs.page = if defaults { "model" } else { "providers" };
                            s.prefs.discovered = Value::Null;
                            s.prefs.fetching = false;
                            s.prefs.discovery_error = None;
                            s.ui.failed = false;
                            s.prefs.probe = None;
                            cx.notify()
                        })),
                )
            }
            let mut detail = div().flex().flex_col().gap(px(10.)).min_w_0()
                .when_else(stacked, |d| d.w_full(), |d| d.flex_1());
            if let Some(c) = selected {
                let provider = field(c, "id");
                let discover = provider.clone();
                let edit = c.clone();
                detail = detail
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .border_b_1()
                            .border_color(crate::theme::color(0x2b2b2b))
                            .pb(px(14.))
                            .child(
                                div()
                                    .min_w_0()
                                    .flex_1()
                                    .child(
                                        div()
                                            .text_size(px(12.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(theme::tr("Provider connection", "服务商连接")),
                                    )
                                    .child(
                                        caption(field(c, "address"))
                                            .truncate()
                                            .font_family(crate::theme::mono())
                                            .text_size(px(9.)),
                                    ),
                            )
                            .when(!defaults && c["subscription"] != true, |d| {
                                d.child(control("edit-connection", "Edit").on_click(cx.listener(
                                    move |s, _, w, cx| {
                                        s.prefs.connection = field(&edit, "id");
                                        s.edit_values(
                                            "connection",
                                            vec![field(&edit, "name"), field(&edit, "address")],
                                            w,
                                            cx,
                                        )
                                    },
                                )))
                            }),
                    )
                    .child(div().flex().items_center().gap(px(8.))
                        .child(div().flex_1().min_w_0().child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child(theme::tr("Deployments","模型部署")))
                        .child(caption(theme::tr("Each row defines one model ID and its hard context limits.","每行对应一个模型 ID 及其上下文上限。")).text_size(px(11.))))
                        .child(control("discover",if self.prefs.fetching {theme::tr("Fetching…","正在获取…")}else{"Fetch models"}).on_click(cx.listener(move|s,_,_,cx|{
                            if s.prefs.fetching {return}
                            s.prefs.fetching = true;
                            s.prefs.discovery_error = None;
                            s.ui.failed = false;
                            let _=s.tx.send(json!({"op":"discover","providerId":discover}));
                            cx.notify()
                        }))));
                if page == "remove" {
                    let remove = provider.clone();
                    detail = detail.child(theme::label("Remove this provider?")).child(
                        div()
                            .flex()
                            .gap(px(6.))
                            .child(control("cancel", "Cancel").on_click(cx.listener(
                                |s, _, _, cx| {
                                    s.prefs.page = "providers";
                                    cx.notify()
                                },
                            )))
                            .child(control("confirm", "Remove").on_click(cx.listener(
                                move |s, _, _, cx| {
                                    if !s.ui.saving {
                                        s.ui.saving = true;
                                        let _ = s.tx.send(
                                            json!({"op":"remove-connection","providerId":remove}),
                                        );
                                        cx.notify()
                                    }
                                },
                            ))),
                    );
                }
                if let Some(error) = self.prefs.discovery_error {
                    detail = detail.child(caption(error));
                }
                let mut models = c["deployments"].as_array().cloned().unwrap_or_default();
                for m in self.prefs.discovered.as_array().into_iter().flatten() {
                    if m.is_string() && !models.iter().any(|d| d["id"] == *m) {
                        models.push(json!({"id":m}))
                    }
                }
                for (i, m) in models.into_iter().enumerate() {
                    let pid = provider.clone();
                    let model = field(&m, "id");
                    let current = pid == self.ui.config["providerId"] && model == self.model;
                    let choose_provider = pid.clone();
                    let choice = model.clone();
                    let limit = |key: &str, label: &'static str| {
                        let value = m[key].as_u64().map(|n| n.to_string()).unwrap_or_else(|| "—".into());
                        div().flex().items_center().gap(px(5.)).flex_none()
                            .child(theme::label(label))
                            .child(div().text_color(theme::color(0xababab)).child(value))
                    };
                    let limits = div().flex().flex_wrap().gap(px(12.)).text_size(px(11.))
                        .line_height(px(16.)).text_color(theme::color(0x929292))
                        .child(limit("contextWindow", "Context"))
                        .child(limit("maxOutputTokens", "Max output"));
                    let select = row(("choose", i)).p_0().size(px(26.)).justify_center()
                        .child(div().size(px(16.)).rounded_full().border_1()
                            .border_color(theme::color(0x444444)).flex().items_center().justify_center()
                            .when(current, |d| d.bg(rgb(theme::accent())).child(icon!("check", 12.).text_color(rgb(0xffffff)))))
                        .on_click(cx.listener(move |s, _, _, _| if !current {
                            let _ = s.tx.send(json!({"op":"choose","id":s.selected,"providerId":choose_provider,"model":choice}));
                        }));
                    // Give the identifier the full row. Model variants often differ only at the end.
                    let name = div().flex().items_center().gap(px(6.)).child(select)
                        .child(div().flex_1().min_w_0().text_size(px(13.)).line_height(px(19.))
                            .font_weight(FontWeight(530.)).child(model.clone()));
                    let mut actions = div().flex().flex_none().gap(px(4.)).items_center();
                    let mut test_label = theme::label("Test").to_owned();
                    if let Some((p, id, res)) = &self.prefs.probe
                        && p == &pid
                        && id == &model
                    {
                        test_label = if res.is_null() {
                            theme::tr("Testing…", "测试中…").into()
                        } else if res["ok"] == true {
                            format!("{} ms", res["latencyMs"])
                        } else {
                            theme::label("Failed").to_string()
                        }
                    }
                    let probe = pid.clone();
                    let deployment = model.clone();
                    actions=actions.child(row(("test",i)).min_w(px(66.)).h(px(28.)).px(px(3.)).justify_center().text_size(px(11.)).bg(theme::color(0x262626)).child(test_label).on_click(cx.listener(move|s,_,_,cx|{
                        s.prefs.probe=Some((probe.clone(),deployment.clone(),Value::Null));
                        let _=s.tx.send(json!({"op":"probe-model","providerId":probe,"model":deployment}));cx.notify()
                    })));
                    if !defaults
                        && m["contextWindow"].is_number()
                        && m["maxOutputTokens"].is_number()
                    {
                        let provider_id = pid.clone();
                        actions = actions.child(
                            row(("limits", i))
                                .size(px(28.))
                                .p_0()
                                .justify_center()
                                .child(icon!("file-pen-line", 14.))
                                .on_click(cx.listener(move |s, _, w, cx| {
                                    s.prefs.connection = provider_id.clone();
                                    s.prefs.detail = field(&m, "id");
                                    s.edit_values(
                                        "deployment",
                                        vec![
                                            m["contextWindow"].to_string(),
                                            m["maxOutputTokens"].to_string(),
                                        ],
                                        w,
                                        cx,
                                    )
                                })),
                        )
                    }
                    let line = div().flex().flex_col().gap(px(3.)).pb(px(10.))
                        .border_b_1().border_color(theme::color(0x313131))
                        .child(name)
                        .child(div().flex().flex_wrap().pl(px(32.)).gap(px(6.))
                            .items_center().justify_between().child(limits).child(actions));
                    detail = detail.child(line)
                }
                if page != "remove" {
                    detail = detail.child(
                        div().flex().mt(px(14.)).child(
                            control("remove", "Remove")
                                .text_color(rgb(0xe28181))
                                .on_click(cx.listener(|s, _, _, cx| {
                                    s.prefs.page = "remove";
                                    cx.notify()
                                })),
                        ),
                    )
                }
            } else {
                detail = detail.child(theme::label("No providers configured."))
            }
            body = body.child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(18.))
                    .when(stacked, |d| d.flex_col())
                    .child(providers)
                    .child(detail),
            );
        }
        div()
            .id("settings")
            .absolute()
            .inset_0()
            .occlude()
            .bg(rgba(if theme::light() { 0x00000042 } else { 0x00000070 }))
            .p(px(if narrow { 8. } else { 24. }))
            .when(chrome::integrated_caption(w), |d| d.pt(px(chrome::HEADER_HEIGHT + 4.)))
            .track_focus(&self.panel_focus)
            .flex()
            .justify_center()
            .items_center()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, _, w, cx| {
                    w.prevent_default();
                    s.close_panel(w, cx)
                }),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .w_full()
                    .h_full()
                    .max_w(px(1120.))
                    .max_h(px(800.))
                    .rounded(px(16.))
                    .overflow_hidden()
                    .bg(crate::theme::color(0x141414))
                    .border_1()
                    .border_color(crate::theme::color(0x323232))
                    .shadow_lg()
                    .occlude()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .justify_between()
                            .h(px(58.))
                            .pl(px(22.))
                            .pr(px(18.))
                            .border_b_1()
                            .border_color(crate::theme::color(0x303030))
                            .child(title("Settings").text_size(px(16.)))
                            .child(
                                button("close-settings", 32.)
                                    .child(icon!("x", 16.))
                                    .on_click(cx.listener(|s, _, w, cx| s.close_panel(w, cx))),
                            ),
                    )
                    .child(div().flex().flex_1().min_h_0().child(nav).child(body))
                    .with_animation(
                        "settings-in",
                        Animation::new(Duration::from_millis(180)),
                        |d, t| d.opacity(1. - (1. - t).powi(3)),
                    ),
            )
            .into_any_element()
    }
}
