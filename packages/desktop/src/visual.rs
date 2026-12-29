// Exercise rendered hit targets on a disposable visual-check window.
use super::*;
use std::time::Duration;
type RectCell = std::cell::Cell<Bounds<Pixels>>;
pub fn measure(cell: &'static std::thread::LocalKey<RectCell>) -> impl IntoElement {
    canvas(move |b, _, _| cell.set(b), |_, _, _, _| {})
        .absolute()
        .inset_0()
        .size_full()
}
thread_local! {
    pub static PASTE:std::cell::Cell<Option<ClipboardItem>>=const{std::cell::Cell::new(None)};
    pub static DRAFT_IMAGE:RectCell=Default::default();
    pub static DRAFT_REMOVE:RectCell=Default::default();
    pub static COMPOSE:RectCell=Default::default();
    pub static TERMINAL:RectCell=Default::default();
    pub static QUOTE:RectCell=Default::default();
    pub static REPLY:RectCell=Default::default();
    pub static FINAL_REPLY:RectCell=Default::default();
    pub static BUBBLE:RectCell=Default::default();
    pub static CARD:RectCell=Default::default();
    pub static RETRY:RectCell=Default::default();
    pub static TASK:RectCell=Default::default();
    pub static MENU:RectCell=Default::default();
    pub static METER: std::cell::Cell<Point<Pixels>> = std::cell::Cell::default();
}
thread_local! {
    pub static CARET:std::cell::Cell<u8>=const{std::cell::Cell::new(0)};
    static SAMPLES:std::cell::RefCell<Option<Vec<Instant>>>=const{std::cell::RefCell::new(None)};
}
pub fn record_frame() {
    SAMPLES.with_borrow_mut(|s| {
        if let Some(v) = s {
            v.push(Instant::now())
        }
    });
}
pub fn click(w: &mut Window, cx: &mut App, x: f32, y: f32) {
    let position = point(px(x), px(y));
    let modifiers = Modifiers::default();
    w.dispatch_event(
        PlatformInput::MouseMove(MouseMoveEvent {
            position,
            modifiers,
            pressed_button: None,
        }),
        cx,
    );
    w.dispatch_event(
        PlatformInput::MouseDown(MouseDownEvent {
            position,
            modifiers,
            button: MouseButton::Left,
            click_count: 1,
            first_mouse: false,
        }),
        cx,
    );
    w.dispatch_event(
        PlatformInput::MouseUp(MouseUpEvent {
            position,
            modifiers,
            button: MouseButton::Left,
            click_count: 1,
        }),
        cx,
    );
}
pub fn check(window: &mut Window, cx: &mut Context<Desktop>, path: String) {
    // Reopening the original conversation during a probe must not launch a second probe.
    static STARTED: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    if STARTED.set(()).is_err() {
        return;
    }
    cx.spawn_in(window, async move |this, cx| {
        if std::env::args().any(|arg| arg == "--idle-check") {
            cx.background_executor().timer(Duration::from_secs(6)).await;
            let _ = cx.update(|w, _| {
                assert!(!w.is_window_active(), "Idle check requires an unfocused window");
                let frame = w.render_to_image().unwrap();
                frame.save(&path).unwrap();
                let bounds = FINAL_REPLY.get();
                let device = |x: Pixels| (f32::from(x) * w.scale_factor()) as u32;
                let visible = (device(bounds.top())..device(bounds.bottom())).any(|y| {
                    (device(bounds.left())..device(bounds.right())).any(|x| frame.get_pixel(x, y).0[0] > 165)
                });
                println!("check memory idle {visible}");
            });
            return;
        }
        if std::env::args().any(|arg| arg == "--chat-check") {
            cx.background_executor()
                .timer(Duration::from_millis(500))
                .await;
            let _ = cx.update(|w, cx| {
                w.draw(cx).clear(cx);
                w.render_to_image().unwrap().save(&path).unwrap();
                let handle = this.upgrade().unwrap();
                let draft = handle.read(cx).drafts["conversation"].clone();
                draft.update(cx, |v, cx| {
                    v.reset(w, cx);
                    v.replace_text_in_range(None, "你好", w, cx)
                });
                w.draw(cx).clear(cx);
                let frame = w.render_to_image().unwrap();
                frame.save(format!("{path}.draft.png")).unwrap();
                let origin = COMPOSE.get().origin;
                let scale = w.scale_factor();
                let x = ((f32::from(origin.x) + 42.) * scale) as u32;
                let y = ((f32::from(origin.y) + 7.) * scale) as u32;
                assert!((y..y + (30. * scale) as u32).any(|j| {
                    (x..x + (40. * scale) as u32).any(|i| frame.get_pixel(i, j).0[0] > 200)
                }));
                // The running exchange fills the viewport. Reveal the earlier reply first.
                handle.read(cx).scroll.scroll_to(gpui::ListOffset::default());
                w.draw(cx).clear(cx);
                let position = BUBBLE.get().center();
                w.dispatch_event(
                    PlatformInput::MouseDown(MouseDownEvent {
                        position,
                        modifiers: Modifiers::default(),
                        button: MouseButton::Right,
                        click_count: 1,
                        first_mouse: false,
                    }),
                    cx,
                );
            });
            cx.background_executor()
                .timer(Duration::from_millis(250))
                .await;
            let _ = cx.update(|w, cx| {
                w.draw(cx).clear(cx);
                w.render_to_image()
                    .unwrap()
                    .save(format!("{path}.menu.png"))
                    .unwrap();
                let handle = this.upgrade().unwrap();
                let s = handle.read(cx);
                let live = s.turns.last().unwrap();
                assert_eq!(live["waiting"], "now");
                assert_eq!(live["content"], "我看看周六有哪些车。");
                let progress = &live["blocks"][1]["tools"][0]["progress"];
                assert_eq!(progress["progressTarget"], "周六去海边的公交路线");
                assert_eq!(progress["progressCount"], "1/2");
                assert!(s.personal() && s.exchange == Some(2) && s.ui.panel == "message-actions");
                assert_eq!(s.ui.data["text"], "我查一下周六的天气。");
                let p = s.ui.anchor;
                click(w, cx, f32::from(p.x) + 18., f32::from(p.y) + 28.);
            });
            cx.background_executor()
                .timer(Duration::from_millis(200))
                .await;
            let _ = cx.update(|w, cx| {
                w.draw(cx).clear(cx);
                let handle = this.upgrade().unwrap();
                let s = handle.read(cx);
                assert_eq!(
                    s.ui.reactions.get("conversation:a:0").map(String::as_str),
                    Some("🩷")
                );
                w.render_to_image()
                    .unwrap()
                    .save(format!("{path}.reacted.png"))
                    .unwrap();
                w.dispatch_event(
                    PlatformInput::MouseDown(MouseDownEvent {
                        position: BUBBLE.get().center(),
                        modifiers: Modifiers::default(),
                        button: MouseButton::Right,
                        click_count: 1,
                        first_mouse: false,
                    }),
                    cx,
                );
            });
            cx.background_executor()
                .timer(Duration::from_millis(250))
                .await;
            let _ = cx.update(|w, cx| {
                w.draw(cx).clear(cx);
                let p = REPLY.get().center();
                click(w, cx, p.x.into(), p.y.into());
            });
            cx.background_executor()
                .timer(Duration::from_millis(250))
                .await;
            let _ = cx.update(|w, cx| {
                let handle = this.upgrade().unwrap();
                // Observe the existing frame without forcing a draw or sending input.
                let frame = w.render_to_image().unwrap();
                frame.save(format!("{path}.quote.png")).unwrap();
                let bounds = QUOTE.get();
                let device = |x: Pixels| (f32::from(x) * w.scale_factor()) as u32;
                let visible = (device(bounds.top())..device(bounds.bottom())).any(|y| {
                    (device(bounds.left())..device(bounds.right())).any(|x| frame.get_pixel(x, y).0[0] > 145)
                });
                assert!(visible, "Quote did not paint after Reply");
                println!(
                    "check memory chat {}",
                    handle
                        .read(cx)
                        .ui
                        .quotes
                        .get("conversation")
                        .map(String::as_str)
                        == Some("我查一下周六的天气。")
                );
            });
            return;
        }
        if std::env::args().any(|arg| arg == "--retry-check") {
            cx.background_executor()
                .timer(Duration::from_millis(500))
                .await;
            let _ = cx.update(|w, cx| {
                w.draw(cx).clear(cx);
                w.render_to_image().unwrap().save(&path).unwrap();
                let draft = this.upgrade().unwrap().read(cx).drafts["conversation"].clone();
                draft.update(cx, |d, cx| d.set_content("未发送的草稿".into(), w, cx));
                let p = RETRY.get().center();
                for _ in 0..2 {
                    click(w, cx, p.x.into(), p.y.into());
                }
            });
            cx.background_executor()
                .timer(Duration::from_millis(400))
                .await;
            let _ = cx.update(|w, cx| {
                let draft = this.upgrade().unwrap().read(cx).drafts["conversation"].clone();
                assert_eq!(draft.read(cx).content.as_ref(), "未发送的草稿");
                let p = CARD.get().center();
                click(w, cx, p.x.into(), p.y.into());
                println!(
                    "check memory retry {}",
                    this.upgrade().unwrap().read(cx).selected == "another"
                );
            });
            return;
        }
        if std::env::args().any(|arg| arg == "--motion") {
            let _ = cx.update(|w, cx| {
                w.activate_window();
                w.draw(cx).clear(cx);
                click(w, cx, 500., 827.);
            });
            CARET.set(0);
            cx.background_executor()
                .timer(Duration::from_millis(300))
                .await;
            SAMPLES.replace(Some(Vec::new()));
            cx.background_executor()
                .timer(Duration::from_millis(5000))
                .await;
            let times = SAMPLES.take().unwrap();
            let mut dt: Vec<_> = times
                .windows(2)
                .map(|pair| (pair[1] - pair[0]).as_micros())
                .collect();
            dt.sort_unstable();
            if !dt.is_empty() {
                println!(
                    "transition animation {} intervals median {}us p95 {}us",
                    dt.len(),
                    dt[dt.len() / 2],
                    dt[dt.len() * 95 / 100]
                );
            }
            println!(
                "transition max interval {:?}us, frames over 25ms {}",
                dt.last(),
                dt.iter().filter(|&&us| us > 25000).count()
            );
            println!(
                "check memory motion {}",
                dt.len() > 200 && dt[dt.len() * 95 / 100] < 22000 && CARET.get() == 3
            );
            return;
        }
        if std::env::args().any(|a| a == "--fixture") {
            cx.background_executor()
                .timer(Duration::from_millis(320))
                .await;
            let Some(handle) = this.upgrade() else { return };
            let _ = cx.update(|w, cx| {
                let state = handle.read(cx);
                let draft = state.drafts[&state.selected].clone();
                draft.focus_handle(cx).focus(w, cx);

                w.draw(cx).clear(cx);
                PASTE.set(Some(ClipboardItem::new_string("Draft".into())));
                w.dispatch_keystroke(Keystroke::parse("cmd-v").unwrap(), cx);
                let home = std::path::PathBuf::from(std::env::var_os("SHUN_HOME").unwrap());
                let image = Image::from_bytes(
                    ImageFormat::Png,
                    std::fs::read(
                        std::env::var_os("SHUN_TEST_PASTE_IMAGE")
                            .map(std::path::PathBuf::from)
                            .unwrap_or_else(|| home.join("attachments/conversation/image/content")),
                    )
                    .unwrap(),
                );
                PASTE.set(Some(ClipboardItem::new_image(&image)));
                w.dispatch_keystroke(Keystroke::parse("cmd-v").unwrap(), cx);
                let mut files = ClipboardItem::new_string("example.txt".into());
                files
                    .entries
                    .push(ClipboardEntry::ExternalPaths(ExternalPaths(
                        vec![home.join("example.txt"), home.join("example.txt")].into(),
                    )));
                PASTE.set(Some(files));
                w.dispatch_keystroke(Keystroke::parse("cmd-v").unwrap(), cx);
                handle.update(cx, |s, cx| s.select("another".into(), w, cx));
            });
            cx.background_executor()
                .timer(Duration::from_millis(200))
                .await;
            let _ = cx.update(|w, cx| {
                handle.update(cx, |s, cx| {
                    s.receive(
                        json!({"op":"send","id":"conversation","text":"Draft"}),
                        Value::Null,
                        w,
                        cx,
                    );
                    println!(
                        "paste-isolation {}",
                        s.selected == "another"
                            && !s.ui.files.contains_key("another")
                            && s.ui
                                .files
                                .get("conversation")
                                .is_some_and(|f| f.items.len() == 2)
                            && s.error.remove("conversation")
                    );
                    s.select("conversation".into(), w, cx);
                })
            });
            cx.background_executor()
                .timer(Duration::from_millis(350))
                .await;
            let _ = cx.update(|w, cx| {
                w.draw(cx).clear(cx);
                w.render_to_image()
                    .unwrap()
                    .save(format!("{path}.attachments.png"))
                    .unwrap();
                // Measurement canvases cover the content box inside each 1px border.
                let card = DRAFT_IMAGE.get().dilate(px(1.));
                let remove = DRAFT_REMOVE.get();
                let composer = COMPOSE.get().dilate(px(1.));
                println!("menu-bounds pasted {card:?} remove {remove:?} composer {composer:?}");
                println!(
                    "paste-layout {}",
                    card.size == size(px(144.), px(112.))
                        && card.origin - composer.origin == point(px(13.), px(11.))
                        && remove.size == size(px(25.), px(25.))
                        && remove.origin - card.origin == point(px(111.), px(8.))
                        && composer.size.height == px(231.)
                );
                let (ok, image) = handle.update(cx, |s, cx| {
                    let files = s.ui.files.get_mut(&s.selected).unwrap();
                    let image = files
                        .items
                        .first()
                        .map(|f| f.path.clone())
                        .unwrap_or_default();
                    let ok = files.items.len() == 2
                        && image.ends_with(".png")
                        && files.items[1].path.ends_with("example.txt")
                        && s.drafts[&s.selected].read(cx).content.as_ref() == "Draft"
                        && std::path::Path::new(&image).exists();
                    files.items.truncate(1);
                    s.drafts[&s.selected].update(cx, |d, cx| d.reset(w, cx));
                    cx.notify();
                    (ok, image)
                });
                w.draw(cx).clear(cx);
                w.render_to_image()
                    .unwrap()
                    .save(format!("{path}.single-image.png"))
                    .unwrap();
                let center = remove.center();
                click(w, cx, f32::from(center.x), f32::from(center.y));
                let s = handle.read(cx);
                println!(
                    "paste-attachments {}",
                    ok && !std::path::Path::new(&image).exists()
                        && s.preview.is_none()
                        && s.ui.files[&s.selected].items.is_empty()
                );
            });
            let _ = cx.update(|w, cx| {
                let state = handle.read(cx);
                let draft = state.drafts[&state.selected].clone();
                draft.update(cx, |d, cx| d.set_content("/".into(), w, cx));
            });
            cx.background_executor()
                .timer(Duration::from_millis(260))
                .await;
            let _ = cx.update(|w, cx| {
                w.draw(cx).clear(cx);
                let frame = w.render_to_image().unwrap();
                let file = format!("{path}.slash.png");
                std::thread::spawn(move || frame.save(file).unwrap());
                w.dispatch_keystroke(Keystroke::parse("down").unwrap(), cx);
                let moved = handle.read(cx).palette.index == 1;
                w.dispatch_keystroke(Keystroke::parse("escape").unwrap(), cx);
                let state = handle.read(cx);
                let draft = state.drafts[&state.selected].clone();
                println!(
                    "slash-move {} dismissed {}",
                    moved,
                    state.palette.dismissed && draft.read(cx).content.as_ref() == "/"
                );
                draft.update(cx, |d, cx| d.set_content("/model".into(), w, cx));
            });
            cx.background_executor()
                .timer(Duration::from_millis(90))
                .await;
            let _ = cx.update(|w, cx| {
                w.dispatch_keystroke(Keystroke::parse("tab").unwrap(), cx);
                println!("slash-model {}", handle.read(cx).ui.panel == "models");
                handle.update(cx, |s, cx| {
                    s.close_panel(w, cx);
                    s.drafts[&s.selected].update(cx, |d, cx| d.reset(w, cx));
                    s.open_preview(
                        std::path::PathBuf::from(std::env::var_os("SHUN_HOME").unwrap())
                            .join("attachments/conversation/image/content"),
                        cx,
                    );
                    s.panel_focus.focus(w, cx);
                    cx.notify();
                });
            });
            cx.background_executor()
                .timer(Duration::from_millis(350))
                .await;
            let _ = cx.update(|w, cx| {
                w.draw(cx).clear(cx);
                let frame = w.render_to_image().unwrap();
                let file = format!("{path}.preview.png");
                std::thread::spawn(move || frame.save(file).unwrap());
                w.dispatch_keystroke(Keystroke::parse("escape").unwrap(), cx);
                assert!(handle.read(cx).preview.is_none());
                w.draw(cx).clear(cx);
                let x = handle.read(cx).ui.width;
                w.dispatch_event(
                    PlatformInput::MouseMove(MouseMoveEvent {
                        position: point(px(x + 3.), px(350.)),
                        modifiers: Modifiers::default(),
                        pressed_button: None,
                    }),
                    cx,
                );
                w.draw(cx).clear(cx);
            });
            cx.background_executor()
                .timer(Duration::from_millis(210))
                .await;
            let _ = cx.update(|w, cx| {
                w.draw(cx).clear(cx);
                let frame = w.render_to_image().unwrap();
                let file = format!("{path}.divider.png");
                std::thread::spawn(move || frame.save(file).unwrap());
                println!("divider-hover {}", handle.read(cx).ui.divider_hover);
            });
        }
        for (name, x, y) in [
            ("session", 0., 0.),
            ("context", 0., 0.),
            ("closed", 0., 0.),
            ("task-menu", 800., 380.),
            ("menu-closed", 98., 24.),
            ("collapsed", 98., 24.),
            ("expanded", 1364., 24.),
            ("environment", 1180., 106.),
            ("review", 1050., 109.),
            ("patch", 800., 400.),
            ("dismissed", 1420., 24.),
            ("browse", 800., 400.),
            ("files-closed", 90., 148.),
            ("search", 100., 850.),
            ("searched", 1331., 24.),
            ("terminal", 1343., 552.),
            ("maximized", 1380., 66.),
            ("terminal-closed", 28., 892.),
            ("plugins", 380., 25.),
            ("skills", 1410., 24.),
            ("hub-closed", 96., 892.),
            ("settings", 1200., 164.),
            ("catalog", 510., 285.),
            ("add", 245., 212.),
            ("defaults", 245., 300.),
            ("appearance", 245., 337.),
            ("agent", 245., 375.),
            #[cfg(target_os = "macos")]
            ("shortcuts", 245., 455.),
            ("publisher", 1250., 89.),
            ("settings-closed", 62., 892.),
            ("device-menu", 70., 814.),
            ("pair", 100., 100.),
            ("pair-closed", 62., 892.),
            ("device-menu-again", 70., 848.),
            ("devices", 100., 100.),
            ("devices-closed", 130., 892.),
            ("more", 70., 814.),
            ("schedules", 1340., 24.),
            ("new-schedule", 400., 125.),
            ("editor-closed", 1405., 24.),
            ("schedules-closed", 80., 73.),
            ("personal", 1402., 34.),
            ("activity", 1272., 106.),
            ("memory", 0., 0.),
        ] {
            cx.background_executor()
                .timer(Duration::from_millis(350))
                .await;
            let Some(handle) = this.upgrade() else { return };
            let _ = cx.update(|w, cx| {
                w.draw(cx).clear(cx);
                let state = handle.read(cx);
                let expected = match name {
                    "task-menu" => "task",
                    "context" => "context",
                    "environment" => "background",
                    "review" | "patch" | "browse" => name,
                    "search" => "search",
                    "activity" => "overview",
                    "memory" => "memories",
                    "settings" | "catalog" | "add" | "defaults" | "appearance" | "agent"
                    | "shortcuts" | "publisher" => "settings",
                    "device-menu" | "device-menu-again" => "device-menu",
                    "pair" => "pair",
                    "devices" => "devices",
                    "more" => "more",
                    "schedules" | "new-schedule" | "editor-closed" => "schedules",
                    "skills" => "skills",
                    "plugins" => "plugins",
                    _ => "",
                };
                let panel = state.ui.panel;
                let personal = state.personal();
                let extra = match name {
                    "task-menu" => {
                        let menu = MENU.get();
                        let trigger = TASK.get();
                        println!("menu-bounds {menu:?} {trigger:?}");
                        menu.size == size(px(166.), px(98.))
                            && menu.origin == trigger.bottom_left() + point(px(-7.), px(6.))
                    }
                    "environment" => {
                        state.ui.project["head"] == "main"
                            && state.ui.project["count"].as_u64().is_some_and(|n| n > 0)
                    }
                    "review" => state.ui.project["changes"].is_array(),
                    "patch" => state.ui.data.is_string(),
                    "browse" => state.ui.data["entries"].is_array(),
                    "terminal" => {
                        let term = TERMINAL.get();
                        let composer = COMPOSE.get();
                        println!("menu-bounds terminal {term:?} composer {composer:?}");
                        state.terminal.is_some()
                            && term.size.height > px(0.)
                            && composer.size.height == px(0.)
                            && (term.bottom() - w.viewport_size().height).abs() <= px(1.)
                    }
                    "maximized" => state.terminal.as_ref().is_some_and(|t| t.full),
                    "terminal-closed" => state.terminal.is_none(),
                    "defaults" => state.prefs.page == "model",
                    "catalog" | "add" | "appearance" | "agent" | "shortcuts" | "publisher" => {
                        state.prefs.page == name
                    }
                    "pair" => state.ui.data["svg"]
                        .as_str()
                        .is_some_and(|s| s.contains("<svg")),
                    "pair-closed" => state.ui.data.is_null(),
                    "devices" => state.ui.data["phones"][0]["name"] == "Fixture",
                    "schedules" | "editor-closed" => {
                        state.ui.data["schedules"][0]["summary"] == "Weekdays · 09:00"
                            && state.panels.draft.is_null()
                    }
                    "new-schedule" => state.panels.draft["taskId"] == "conversation",
                    "plugins" | "skills" => state.ui.data.is_array(),
                    _ => true,
                };
                let ok = extra
                    && panel == expected
                    && state.sidebar == (name != "collapsed")
                    && personal == matches!(name, "personal" | "activity" | "memory");
                println!("transition {name} {ok}");
                if name == "search" {
                    assert!(state.search.focus_handle(cx).is_focused(w));
                    assert!(state.matches().len() > 1);
                    w.dispatch_keystroke(Keystroke::parse("down").unwrap(), cx);
                    println!("search-down {}", handle.read(cx).ui.active);
                    w.dispatch_keystroke(Keystroke::parse("up").unwrap(), cx);
                    println!("search-up {}", handle.read(cx).ui.active);
                }
                let state = handle.read(cx);
                if name == "searched" || name == "dismissed" {
                    println!(
                        "focus-return {name} {}",
                        state.drafts[&state.selected].focus_handle(cx).is_focused(w)
                    );
                }
                if matches!(name, "searched" | "dismissed") {
                    let draft = state.drafts[&state.selected].clone();
                    w.dispatch_keystroke(Keystroke::parse("x").unwrap(), cx);
                    println!(
                        "input-return {name} {}",
                        draft.read(cx).content.as_ref() == "x"
                    );
                    draft.update(cx, |d, cx| d.reset(w, cx));
                }
                let state = handle.read(cx);
                if name == "personal" {
                    println!("accent-updated {}", state.mark_accent == 0xfb0f77);
                }
                if name == "activity" || name == "memory" {
                    println!("personal-data {name} {}", state.ui.data.is_object());
                }
                if name == "terminal" && std::env::args().any(|a| a == "--fixture") {
                    for key in ["p", "w", "d", "enter"] {
                        w.dispatch_keystroke(Keystroke::parse(key).unwrap(), cx);
                    }
                }
                let state = handle.read(cx);
                if name == "maximized" {
                    let output = state
                        .terminal
                        .as_ref()
                        .map(|t| t.frame.to_string())
                        .unwrap_or_default();
                    println!(
                        "terminal-output {}",
                        output.contains("shun-interactions-") && output.contains("pwd")
                    );
                }
                if name == "session" && std::env::args().any(|a| a == "--fixture") {
                    let scroll = state.scroll.clone();
                    for x in [320., 720., 1380.] {
                        let before = scroll.logical_scroll_top();
                        w.dispatch_event(
                            PlatformInput::Scroll(ScrollEvent {
                                position: point(px(x), px(350.)),
                                delta: ScrollDelta::Pixels(point(px(0.), px(64.))),
                                modifiers: Modifiers::default(),
                                touch_phase: TouchPhase::Moved,
                                source: ScrollSource::Pointer,
                            }),
                            cx,
                        );
                        assert_ne!(scroll.logical_scroll_top(), before, "Scroll missed at {x}");
                        scroll.scroll_to(before);
                    }
                    println!("scroll-gutters true");
                }
                let state = handle.read(cx);
                if name == "session" {
                    let draft = state.drafts[&state.selected].clone();
                    draft.update(cx, |d, cx| d.exercise(w, cx));
                }
                if name == "personal" && std::env::args().any(|a| a == "--fixture") {
                    w.dispatch_event(
                        PlatformInput::Scroll(ScrollEvent {
                            position: point(px(720.), px(350.)),
                            delta: ScrollDelta::Pixels(point(px(0.), px(300.))),
                            modifiers: Modifiers::default(),
                            touch_phase: TouchPhase::Moved,
                            source: ScrollSource::Pointer,
                        }),
                        cx,
                    );
                    w.draw(cx).clear(cx);
                }
                let state = handle.read(cx);
                println!(
                    "check {name} sidebar={} panel={} personal={}",
                    state.sidebar,
                    state.ui.panel,
                    state.personal()
                );
                let frame = w.render_to_image().unwrap();
                let file = format!("{path}.{name}.png");
                std::thread::spawn(move || frame.save(file).unwrap());
                let (x, y) = if name == "closed" {
                    let center = TASK.get().center();
                    (f32::from(center.x), f32::from(center.y))
                } else if matches!(name, "session" | "context") {
                    let center = METER.get();
                    (f32::from(center.x), f32::from(center.y))
                } else {
                    (x, y)
                };
                if x > 0. {
                    if name == "searched" {
                        COMPOSE.set(Default::default())
                    }
                    click(w, cx, x, y);
                    w.refresh();
                    // Start entrance animations before waiting for the settled frame.
                    w.draw(cx).clear(cx);
                }
            });
        }
    })
    .detach();
}
