use super::*;
use chrome::button;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Default)]
pub struct PanelState {
    pub device: f64,
    pub navigation: String,
    pub url: String,
    pub address: Option<Entity<TextInput>>,
    pub full: bool,
    pub debug: bool,
    pub browser_frame: Option<Arc<Image>>,
    pub(super) draft: Value,
    fields: HashMap<&'static str, Entity<TextInput>>,
    query: Option<Entity<TextInput>>,
    filter: &'static str,
    confirm: String,
    picking: bool,
    qr: Option<Arc<Image>>,
}
fn remaining(data: &Value) -> u64 {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    data["expiresAt"]
        .as_u64()
        .unwrap_or_default()
        .saturating_sub(now)
        .div_ceil(1000)
}
fn action(key: impl Into<ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    row(key)
        .bg(crate::theme::color(0x282828))
        .text_size(px(13.))
        .h(px(32.))
        .child(theme::label(&label.into()).to_owned())
}
fn stack() -> Div {
    div().flex().flex_col().gap(px(12.))
}
fn line() -> Div {
    div().flex().items_center().gap(px(8.))
}
fn muted(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(13.))
        .text_color(crate::theme::color(0xa4a4a4))
        .child(text.into())
}
impl Desktop {
    pub fn panel_request(&mut self, mut req: Value, cx: &mut Context<Self>) {
        if self.ui.saving {
            return;
        }
        self.ui.saving = true;
        self.ui.failed = false;
        req["generation"] = json!(self.prefs.generation);
        if req["id"].is_null() {
            req["id"] = json!(self.selected)
        }
        let _ = self.tx.send(req);
        cx.notify()
    }
    pub fn panel_result(&mut self, req: &Value, result: Value, cx: &mut Context<Self>) {
        if req["generation"] != self.prefs.generation {
            return;
        }
        self.ui.saving = false;
        self.ui.failed = result.is_null();
        if self.ui.failed {
            return;
        }
        self.ui.data = result;
        self.panels.confirm.clear();
        if self.ui.panel == "pair" {
            self.panels.qr = Some(Arc::new(Image::from_bytes(
                ImageFormat::Svg,
                field(&self.ui.data, "svg").into_bytes(),
            )));
            let generation = self.prefs.generation;
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(Duration::from_secs(1)).await;
                    if !this
                        .update(cx, |s, cx| {
                            if generation != s.prefs.generation || s.ui.panel != "pair" {
                                return false;
                            }
                            cx.notify();
                            remaining(&s.ui.data) > 0
                        })
                        .unwrap_or(false)
                    {
                        break;
                    }
                }
            })
            .detach()
        }
        if self.ui.panel == "schedules" {
            if self.panels.query.is_none() {
                let search = editor(cx, "Search scheduled tasks", false);
                cx.observe(&search, |_, _, cx| cx.notify()).detach();
                self.panels.query = Some(search);
            }
            self.panels.draft = Value::Null;
            self.panels.fields.clear();
        }
    }
    fn exit_button(&self, cx: &Context<Self>) -> Stateful<Div> {
        button("close-panel", 30.)
            .child(icon!("x", 16.))
            .on_click(cx.listener(|s, _, w, cx| s.close_panel(w, cx)))
    }
    pub fn device_panel(&self, cx: &Context<Self>) -> Div {
        let pair = self.ui.panel == "pair";
        let mut body = stack().p(px(20.)).text_size(px(14.));
        let head = line()
            .h(px(58.))
            .px(px(12.))
            .border_b_1()
            .border_color(crate::theme::color(0x303030))
            .child(div().w(px(30.)))
            .child(
                div()
                    .flex_1()
                    .text_center()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(if pair {
                        "Pair a device"
                    } else {
                        "Remote computers"
                    }),
            )
            .child(self.exit_button(cx));
        if pair {
            let seconds = remaining(&self.ui.data);
            body = body.items_center().text_center();
            if self.ui.saving {
                body = body.child(theme::label("Creating a secure connection…"))
            } else if self.ui.failed || seconds == 0 {
                body = body
                    .child(if self.ui.failed {
                        "Could not start pairing"
                    } else {
                        "Code expired"
                    })
                    .child(
                        action(
                            "retry",
                            if self.ui.failed {
                                "Try again"
                            } else {
                                "Refresh code"
                            },
                        )
                        .on_click(
                            cx.listener(|s, _, _, cx| s.panel_request(json!({"op":"pair"}), cx)),
                        ),
                    )
            } else if let Some(image) = &self.panels.qr {
                body=body.child(img(image.clone()).size(px(248.)).bg(crate::theme::color(0xffffff)))
                .child(div().font_weight(FontWeight::SEMIBOLD).child(theme::label("Scan with Shun Mobile, or paste this code into another Shun")))
                .child(muted("Your phone can scan this code. Another Shun on your network can paste the code below instead."))
                .child(muted(format!("Expires in {}:{:02}",seconds/60,seconds%60)))
                .child(action("copy-pair","Copy pairing code").child(icon!("copy",14.)).on_click(cx.listener(|s,_,_,cx|{
                    if remaining(&s.ui.data)>0{cx.write_to_clipboard(ClipboardItem::new_string(field(&s.ui.data,"qr")))}
                })))
            }
        } else {
            body = body.child(
                action("connect", "Paste pairing code and connect").on_click(cx.listener(
                    |s, _, _, cx| {
                        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                            s.panel_request(json!({"op":"connect","text":text.trim()}), cx)
                        } else {
                            s.ui.failed = true;
                            cx.notify()
                        }
                    },
                )),
            );
            for (kind, label, op) in [
                ("computers", "Computers", "disconnect"),
                ("phones", "Phones", "forget"),
            ] {
                body = body.child(muted(label));
                let entries = self.ui.data[kind]
                    .as_array()
                    .map(Vec::as_slice)
                    .unwrap_or_default();
                if entries.is_empty() {
                    body = body.child(muted(if self.ui.saving {
                        "Loading…"
                    } else {
                        "No paired devices"
                    }))
                }
                for (i, dev) in entries.iter().enumerate() {
                    let id = field(dev, "id");
                    let state = if kind == "phones" {
                        if dev["connected"] == true {
                            "Connected".into()
                        } else {
                            "Offline".into()
                        }
                    } else {
                        field(dev, "state")
                    };
                    body = body.child(
                        line()
                            .child(div().flex_1().child(field(dev, "name")))
                            .child(muted(state))
                            .child(
                                action(
                                    (kind, i),
                                    if self.panels.confirm == id {
                                        "Confirm removal"
                                    } else {
                                        "Unpair"
                                    },
                                )
                                .on_click(cx.listener(
                                    move |s, _, _, cx| {
                                        if s.panels.confirm == id {
                                            s.panel_request(json!({"op":op,"target":id}), cx)
                                        } else {
                                            s.panels.confirm = id.clone();
                                            cx.notify()
                                        }
                                    },
                                )),
                            ),
                    )
                }
            }
        }
        div().child(head).child(body)
    }
    fn open_schedule(&mut self, draft: Value, w: &mut Window, cx: &mut Context<Self>) {
        self.panels.picking = false;
        self.panels.confirm.clear();
        self.ui.failed = false;
        for (key, label) in [
            ("name", "Name"),
            ("prompt", "Prompt"),
            ("at", "YYYY-MM-DDTHH:mm"),
            ("time", "HH:mm"),
            ("cron", "Five-field cron"),
            ("timezone", "Timezone"),
        ] {
            let input = editor(cx, label, key == "prompt");
            input.update(cx, |e, cx| e.set_content(field(&draft, key), w, cx));
            self.panels.fields.insert(key, input);
        }
        self.panels.fields["name"].focus_handle(cx).focus(w, cx);
        self.panels.draft = draft;
        cx.notify()
    }
    fn schedule_field(&self, key: &'static str, label: &'static str) -> Div {
        stack().gap(px(6.)).child(muted(label)).child(
            div()
                .rounded(px(9.))
                .bg(crate::theme::color(0x242424))
                .p(px(10.))
                .child(self.panels.fields[key].clone()),
        )
    }
    fn options(
        &self,
        key: &'static str,
        items: &[(&'static str, &'static str)],
        cx: &Context<Self>,
    ) -> Div {
        let mut d = line().flex_wrap();
        for &(value, label) in items {
            d = d.child(
                action(value, label)
                    .when(self.panels.draft[key] == value, |r| {
                        r.bg(crate::theme::color(0x404040))
                            .text_color(crate::theme::color(0xffffff))
                    })
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.panels.draft[key] = json!(value);
                        cx.notify()
                    })),
            )
        }
        d
    }
    fn schedule_editor(&self, cx: &Context<Self>) -> Div {
        let draft = &self.panels.draft;
        let new = draft["id"].is_null();
        let task = self
            .tasks
            .iter()
            .find(|t| t["id"] == draft["taskId"])
            .map(|t| field(t, "title"))
            .unwrap_or_else(|| "Choose a task".into());
        let mut form = stack()
            .child(
                line()
                    .child(div().flex_1().text_size(px(20.)).child(if new {
                        "Create scheduled task"
                    } else {
                        "Edit scheduled task"
                    }))
                    .child(
                        button("dismiss-editor", 28.)
                            .child(icon!("x", 15.))
                            .on_click(cx.listener(|s, _, _, cx| {
                                s.panels.draft = Value::Null;
                                s.ui.failed = false;
                                cx.notify()
                            })),
                    ),
            )
            .child(muted(
                "At run time, a normal message is sent in the selected task.",
            ))
            .child(self.schedule_field("name", "Name"))
            .child(
                action("task-picker", task)
                    .overflow_hidden()
                    .on_click(cx.listener(move |s, _, _, cx| {
                        if new {
                            s.panels.picking = !s.panels.picking;
                            cx.notify()
                        }
                    })),
            );
        if self.panels.picking {
            let mut picker = div().id("task-options").max_h(px(160.)).overflow_y_scroll();
            for (i, t) in self
                .tasks
                .iter()
                .enumerate()
                .filter(|(_, t)| t["archivedAt"].is_null())
            {
                let id = t["id"].clone();
                picker = picker.child(row(("task-option", i)).child(field(t, "title")).on_click(
                    cx.listener(move |s, _, _, cx| {
                        s.panels.draft["taskId"] = id.clone();
                        s.panels.picking = false;
                        cx.notify()
                    }),
                ))
            }
            form = form.child(picker);
        }
        form = form
            .child(self.schedule_field("prompt", "Prompt"))
            .child(muted("Frequency"))
            .child(self.options(
                "mode",
                &[
                    ("once", "Once"),
                    ("hourly", "Hourly"),
                    ("daily", "Daily"),
                    ("weekdays", "Weekdays"),
                    ("weekly", "Weekly"),
                    ("custom", "Custom cron"),
                ],
                cx,
            ));
        if draft["mode"] == "once" {
            form = form.child(self.schedule_field("at", "Run at"))
        } else {
            form = form.child(if draft["mode"] == "custom" {
                self.schedule_field("cron", "Five-field cron")
            } else {
                self.schedule_field("time", "Time")
            });
            if draft["mode"] == "weekly" {
                form = form.child(self.options(
                    "weekday",
                    &[
                        ("0", "Sun"),
                        ("1", "Mon"),
                        ("2", "Tue"),
                        ("3", "Wed"),
                        ("4", "Thu"),
                        ("5", "Fri"),
                        ("6", "Sat"),
                    ],
                    cx,
                ))
            }
            form = form
                .child(self.schedule_field("timezone", "Timezone"))
                .child(muted("If missed"))
                .child(self.options(
                    "missedPolicy",
                    &[
                        ("run_once", "Run once after resume"),
                        ("skip", "Skip until next time"),
                    ],
                    cx,
                ))
        }
        let mut buttons = line().flex_wrap();
        if !new {
            buttons = buttons.child(action("go-task", "Open task").on_click(
                cx.listener(|s, _, w, cx| s.select(field(&s.panels.draft, "taskId"), w, cx)),
            ));
            let enabled = draft["status"] != "active";
            for (op, label) in [
                ("schedule-state", if enabled { "Resume" } else { "Pause" }),
                ("schedule-run", "Run now"),
                (
                    "schedule-remove",
                    if self.panels.confirm == "remove" {
                        "Confirm delete"
                    } else {
                        "Delete"
                    },
                ),
            ] {
                buttons =
                    buttons.child(action(op, label).on_click(cx.listener(move |s, _, _, cx| {
                        if op == "schedule-remove" && s.panels.confirm != "remove" {
                            s.panels.confirm = "remove".into();
                            cx.notify();
                            return;
                        }
                        s.panel_request(
                            json!({"op":op,"target":s.panels.draft["id"],"enabled":enabled}),
                            cx,
                        )
                    })))
            }
        }
        form.child(buttons.child(div().flex_1()).child(action("save-schedule",if self.ui.saving{"Saving…"}else{"Save"}).on_click(cx.listener(move |s,_,_,cx|{
            let mut target=s.panels.draft.clone();
            for (&key,input) in &s.panels.fields{target[key]=json!(input.read(cx).content.to_string())}
            s.panel_request(json!({"op":if new{"schedule-create"}else{"schedule-edit"},"id":target["taskId"],"target":target}),cx)
        }))))
    }
    pub fn schedules_page(&self, cx: &Context<Self>) -> Div {
        let mut page = stack().flex_1().min_w_0().h_full().relative().child(
            line()
                .h(px(48.))
                .px(px(20.))
                .when(!self.sidebar, |d| d.pl(px(92.)))
                .border_b_1()
                .border_color(crate::theme::color(0x292929))
                .child(theme::label("Schedule"))
                .child(div().flex_1())
                .child(
                    action("new-schedule", "Create")
                        .child(icon!("plus", 15.))
                        .on_click(cx.listener(|s, _, w, cx| {
                            if !s.ui.data["draft"].is_null() {
                                s.open_schedule(s.ui.data["draft"].clone(), w, cx)
                            }
                        })),
                )
                .child(self.exit_button(cx)),
        );
        let mut body = stack()
            .w_full()
            .max_w(px(780.))
            .pt(px(50.))
            .pb(px(100.))
            .child(
                div()
                    .text_size(px(27.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(theme::label("Schedule")),
            )
            .child(muted(
                "Schedule future work, set reminders, or monitor for updates.",
            ));
        let items = self.ui.data["schedules"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        let mut query = String::new();
        if let Some(search) = &self.panels.query {
            query = search.read(cx).content.trim().to_lowercase();
            body = body.child(
                line()
                    .mt(px(12.))
                    .bg(crate::theme::color(0x202020))
                    .p(px(10.))
                    .rounded(px(10.))
                    .child(icon!("search", 15.))
                    .child(div().flex_1().child(search.clone())),
            );
        }
        let mut filters = line();
        for (key, label) in [
            ("", "All"),
            ("active", "Active"),
            ("paused", "Paused"),
            ("completed", "Completed"),
        ] {
            let count = items
                .iter()
                .filter(|v| key.is_empty() || v["status"] == key)
                .count();
            filters = filters.child(
                action(label, format!("{label}  {count}"))
                    .when(self.panels.filter == key, |r| {
                        r.bg(crate::theme::color(0x393939))
                    })
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.panels.filter = key;
                        cx.notify()
                    })),
            )
        }
        body = body.child(filters);
        let mut empty = true;
        for (i, v) in items.iter().enumerate() {
            if !self.panels.filter.is_empty() && v["status"] != self.panels.filter {
                continue;
            }
            let task = self
                .tasks
                .iter()
                .find(|t| t["id"] == v["taskId"])
                .map(|t| field(t, "title"))
                .unwrap_or_else(|| "Missing task".into());
            let name = field(v, "name");
            if !query.is_empty()
                && !format!("{name} {} {task}", field(v, "prompt"))
                    .to_lowercase()
                    .contains(&query)
            {
                continue;
            }
            empty = false;
            let status = match v["lastStatus"].as_str() {
                Some("queued") => "Queued".into(),
                Some("running") => "Running".into(),
                Some("failed") => "Failed".into(),
                Some("partial") => "Partial".into(),
                Some("blocked") => "Blocked".into(),
                Some("no_change") => "No change".into(),
                _ if v["status"] == "active" && !v["next"].is_null() => field(v, "next"),
                _ => field(v, "status"),
            };
            body = body.child(
                row(("schedule", i))
                    .h(px(68.))
                    .child(icon!("clock", 17.))
                    .child(
                        stack()
                            .gap(px(4.))
                            .flex_1()
                            .overflow_hidden()
                            .child(name)
                            .child(muted(field(v, "summary"))),
                    )
                    .child(muted(task).w(px(180.)).truncate())
                    .child(muted(status))
                    .child(icon!("chevron-down", 15.))
                    .on_click(cx.listener(move |s, _, w, cx| {
                        let v = &s.ui.data["schedules"][i];
                        let mut draft = v["draft"].clone();
                        draft["id"] = v["id"].clone();
                        draft["status"] = v["status"].clone();
                        s.open_schedule(draft, w, cx)
                    })),
            )
        }
        if empty {
            body = body.child(div().pt(px(70.)).text_center().child(if self.ui.failed {
                "Could not load scheduled tasks"
            } else if self.ui.saving {
                "Loading…"
            } else if query.is_empty() {
                "No scheduled tasks yet"
            } else {
                "No matching scheduled tasks"
            }))
        }
        page = page.child(
            div()
                .id("schedule-body")
                .flex_1()
                .overflow_y_scroll()
                .px(px(24.))
                .child(div().flex().justify_center().child(body)),
        );
        if !self.panels.draft.is_null() {
            page = page.child(
                div()
                    .absolute()
                    .inset_0()
                    .bg(rgba(0x00000099))
                    .flex()
                    .items_center()
                    .justify_center()
                    .occlude()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|s, _, _, cx| {
                            s.panels.draft = Value::Null;
                            s.ui.failed = false;
                            cx.notify()
                        }),
                    )
                    .child(
                        div()
                            .id("editor-scroll")
                            .w(px(600.))
                            .max_w(relative(0.95))
                            .max_h(relative(0.92))
                            .overflow_y_scroll()
                            .bg(crate::theme::color(0x181818))
                            .rounded(px(18.))
                            .p(px(24.))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .child(self.schedule_editor(cx))
                            .when(self.ui.failed, |d| {
                                d.child(muted("Could not update scheduled task."))
                            }),
                    ),
            )
        }
        page
    }
}
