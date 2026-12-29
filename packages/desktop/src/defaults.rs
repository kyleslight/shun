use super::*;
use theme::{color, tr};

fn heading(label: &'static str, detail: &'static str) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .text_size(px(12.))
        .line_height(px(17.))
        .font_weight(FontWeight(590.))
        .child(label)
        .child(
            div()
                .mt(px(3.))
                .max_w(px(520.))
                .text_size(px(10.5))
                .line_height(px(15.225))
                .font_weight(FontWeight::NORMAL)
                .text_color(color(0x929292))
                .child(detail),
        )
}
fn group() -> Div {
    div()
        .flex()
        .flex_col()
        .flex_none()
        .px(px(20.))
        .py(px(18.))
        .border_t_1()
        .border_color(color(0x292929))
}
fn count(n: u64) -> String {
    let mut s = n.to_string();
    let mut i = s.len();
    while i > 3 {
        i -= 3;
        s.insert(i, ',');
    }
    s
}
impl Desktop {
    fn selector(
        &self,
        key: &'static str,
        label: &'static str,
        current: String,
        entries: Vec<(String, String, String)>,
        cx: &Context<Self>,
    ) -> Div {
        let open = self.prefs.dropdown == key;
        let mut col = div()
            .flex_1()
            .min_w_0()
            .text_size(px(10.5))
            .text_color(color(0x929292))
            .child(label)
            .child(
                row(key)
                    .w_full()
                    .mt(px(6.))
                    .h(px(38.))
                    .px(px(12.))
                    .border_1()
                    .border_color(color(0x292929))
                    .bg(color(0x161616))
                    .text_color(color(0xeeeeee))
                    .text_size(px(12.))
                    .child(div().min_w_0().flex_1().truncate().child(current))
                    .child(if open {
                        icon!("chevron-up", 14.)
                    } else {
                        icon!("chevron-down", 14.)
                    })
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.prefs.dropdown = if open { "" } else { key };
                        cx.notify()
                    })),
            );
        if open {
            let mut options = div()
                .id(("choices", usize::from(key == "model-choice")))
                .max_h(px(200.))
                .overflow_y_scroll()
                .rounded(px(8.))
                .p(px(4.))
                .bg(color(0x222222));
            for (i, (name, provider, model)) in entries.into_iter().enumerate() {
                options = options.child(
                    row(("choice", i))
                        .h(px(30.))
                        .w_full()
                        .text_size(px(12.))
                        .child(div().truncate().child(name))
                        .on_click(cx.listener(move |s, _, _, cx| {
                            s.prefs.dropdown = "";
                            s.prefs.connection = provider.clone();
                            let _ = s
                                .tx
                                .send(json!({"op":"choose","providerId":provider,"model":model}));
                            cx.notify()
                        })),
                )
            }
            col = col.child(options)
        }
        col
    }
    pub fn update_temperature(&mut self, x: Pixels, cx: &mut Context<Self>) {
        if let Some(b) = self.prefs.slider {
            let value = (20. * f32::from(x - b.left()) / f32::from(b.size.width).max(1.))
                .round()
                .clamp(0., 20.) as f64
                / 10.;
            self.prefs.values["temperature"] = json!(value);
            cx.notify()
        }
    }
    pub fn defaults_panel(&self, cx: &Context<Self>) -> Div {
        let config = &self.ui.config;
        let connections = config["connections"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        let Some(active) = connections
            .iter()
            .find(|c| c["id"] == config["providerId"])
            .or_else(|| connections.first())
        else {
            return div().child(tr("No providers configured.", "尚未配置服务商。"));
        };
        let models = active["deployments"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        let current = models
            .iter()
            .find(|m| m["id"] == config["model"])
            .or_else(|| models.first())
            .unwrap_or(&Value::Null);
        let name = |m: &Value| {
            m["name"]
                .as_str()
                .unwrap_or_else(|| m["id"].as_str().unwrap_or_default())
                .to_owned()
        };
        let choices = connections
            .iter()
            .filter_map(|c| {
                Some((
                    field(c, "name"),
                    field(c, "id"),
                    c["deployments"][0]["id"].as_str()?.to_owned(),
                ))
            })
            .collect();
        let deployments = models
            .iter()
            .map(|m| (name(m), field(active, "id"), field(m, "id")))
            .collect();
        let choose=group().border_0().child(div().flex().gap(px(20.)).child(heading(tr("Default deployment","默认部署"),tr("Providers define deployments; this page only chooses which one to use.","服务商负责定义部署，此处选择使用哪个部署。")))
            .child(row("manage").h(px(28.)).text_size(px(10.5)).child(tr("Manage providers","管理服务商")).on_click(cx.listener(|s,_,_,cx|{s.prefs.page="providers";s.prefs.dropdown="";cx.notify()}))))
            .child(div().flex().gap(px(12.)).mt(px(16.)).child(self.selector("provider-choice",tr("Provider","服务商"),field(active,"name"),choices,cx))
                .child(self.selector("model-choice",tr("Model","模型"),name(current),deployments,cx)))
            .child(div().mt(px(9.)).truncate().font_family(crate::theme::mono()).text_size(px(9.5)).text_color(color(0x6d6d6d)).child(field(active,"address")));
        let temp = self.prefs.values["temperature"].as_f64().unwrap_or(1.);
        let bounds = std::rc::Rc::new(std::cell::Cell::new(Bounds::default()));
        let measured = bounds.clone();
        let slider = div()
            .id("temperature")
            .mt(px(13.))
            .h(px(18.))
            .relative()
            .cursor_pointer()
            .child(
                canvas(move |b, _, _| measured.set(b), |_, _, _, _| {})
                    .absolute()
                    .inset_0(),
            )
            .child(
                div()
                    .absolute()
                    .top(px(7.))
                    .w_full()
                    .h(px(4.))
                    .rounded_full()
                    .bg(color(0x353535)),
            )
            .child(
                div()
                    .absolute()
                    .top(px(1.5))
                    .left(relative(temp as f32 / 2.))
                    .ml(px(-7.5))
                    .size(px(15.))
                    .rounded_full()
                    .border(px(3.))
                    .border_color(color(0x1b1b1b))
                    .bg(rgb(theme::accent())),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |s, e: &MouseDownEvent, _, cx| {
                    s.prefs.slider = Some(bounds.get());
                    s.update_temperature(e.position.x, cx)
                }),
            );
        let generation = group()
            .child(
                div()
                    .flex()
                    .child(heading(
                        tr("Generation behavior", "生成行为"),
                        tr(
                            "Temperature changes answer variation without changing the deployment.",
                            "温度只改变回答的变化程度，不修改部署配置。",
                        ),
                    ))
                    .child(
                        div()
                            .rounded(px(7.))
                            .bg(color(0x161616))
                            .px(px(9.))
                            .text_size(px(12.))
                            .line_height(px(27.))
                            .child(format!("{temp:.1}")),
                    ),
            )
            .child(slider)
            .child(
                div()
                    .flex()
                    .justify_between()
                    .text_color(color(0x6d6d6d))
                    .text_size(px(9.5))
                    .child(tr("More consistent", "更稳定"))
                    .child(tr("More varied", "更多变化")),
            )
            .child(self.preference(
                "reasoningEffort",
                "Reasoning effort",
                &[("off", "Off"), ("low", "Low"), ("medium", "Medium"), ("high", "High")],
                cx,
            ))
            .child(self.preference(
                "executionStrategy",
                "Working style",
                &[
                    ("fast", "Fast"),
                    ("balanced", "Balanced"),
                    ("deliberate", "Deliberate"),
                ],
                cx,
            ));
        let total = current["contextWindow"].as_u64().unwrap_or_default();
        let output = current["maxOutputTokens"].as_u64().unwrap_or_default();
        let limits=group().child(heading(tr("Deployment limits","部署上限"),tr("Read-only here. Context and output limits are edited under Providers.","此处只读，上下文与输出上限在服务商中编辑。")))
            .child(div().flex().items_end().justify_between().mt(px(16.)).child(div().text_size(px(22.)).child(format!("{} {}",count(total),tr("total","总窗口")))).child(tr("Context budget for each request","每次请求的上下文预算")))
            .child(div().mt(px(10.)).rounded_full().overflow_hidden().flex().justify_end().bg(rgb(theme::accent())).h(px(8.)).child(div().w(relative((output as f32/total.max(1) as f32).min(1.))).bg(color(0x6d6d6d)).h_full()))
            .child(div().flex().justify_between().mt(px(10.)).child(format!("{}   {}",tr("Conversation budget","对话可用"),count(total.saturating_sub(output)))).child(format!("{}   {}",tr("Max output","最大输出"),count(output))))
            .child(div().flex().mt(px(20.)).items_center().child(heading(tr("Automatic context management","自动上下文管理"),tr("Shun summarizes older turns before the conversation budget is exhausted.","Shun 会在对话空间用尽前总结较早内容。"))).child(icon!("check",14.)).child(tr("Always on","始终启用")));
        div()
            .rounded(px(11.))
            .bg(color(0x1b1b1b))
            .text_size(px(11.))
            .child(choose)
            .child(generation)
            .child(limits)
    }
}
