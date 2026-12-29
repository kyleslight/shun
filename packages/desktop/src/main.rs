#![cfg_attr(windows, windows_subsystem = "windows")]
mod editor;
#[cfg(windows)]
mod windows_input;
mod host;
#[cfg(target_os = "macos")]
mod plugin_host;
mod theme;
use editor::{TextInput, editor};
use gpui::{prelude::*, *};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::Instant,
};

actions!(
    desktop,
    [
        NewTask,
        Search,
        SearchUp,
        SearchDown,
        Submit,
        QueueMessage,
        Escape,
        Quit,
        OpenSettings
    ]
);
macro_rules! icon {
    ($name:literal,$size:expr) => {
        svg()
            .text_color(crate::theme::color(0xababab))
            .data(include_bytes!(concat!("../icons/", $name, ".svg")))
            .size(px($size))
            .flex_none()
    };
}
mod attachments;
mod chrome;
mod defaults;
mod motion;
mod panels;
mod preferences;
mod preview;
mod slash;
mod terminal;
mod transcript;
#[cfg(target_os = "macos")]
mod update;
#[cfg(not(target_os = "macos"))]
#[path = "portable_update.rs"]
mod update;
#[cfg(feature = "visual-check")]
mod visual;
mod workspace;
mod workbench;
struct Desktop {
    updater: update::Updater,
    palette: slash::Palette,
    preview: Option<preview::Preview>,
    #[cfg(feature = "visual-check")]
    dock_height: Pixels,
    ui: chrome::Interface,
    terminal: Option<terminal::Panel>,
    prefs: preferences::Preferences,
    shortcut: preferences::Shortcut,
    panels: panels::PanelState,
    mark: Arc<RenderImage>,
    mark_accent: u32,
    mark_light: bool,
    open_tools: HashMap<(String, String), Value>,
    expanded: HashSet<(usize, usize)>,
    selection: transcript::Selection,
    feedback: transcript::Feedback,
    feed_focus: FocusHandle,
    panel_focus: FocusHandle,
    tx: host::Sender,
    tasks: Vec<Value>,
    selected: String,
    turns: Vec<Value>,
    arrivals: HashMap<String, Instant>,
    sequence: Option<u64>,
    drafts: HashMap<String, Entity<TextInput>>,
    pending: HashSet<String>,
    running: bool,
    workbench: workbench::Workbench,
    progress_clock: Option<Task<()>>,
    preview_presented: bool,
    project_filter: Entity<TextInput>,
    search: Entity<TextInput>,
    edit: Entity<TextInput>,
    searching: bool,
    sidebar: bool,
    online: bool,
    last_preferences_read: Option<Instant>,
    model: String,
    error: HashSet<String>,
    logo: Arc<RenderImage>,
    scroll: ListState,
    exchange: Option<usize>,
}

fn field(v: &Value, key: &str) -> String {
    v[key].as_str().unwrap_or_default().to_owned()
}
impl Desktop {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        #[cfg(target_os = "macos")]
        Self::listen_for_preview(cx);
        let (tx, rx) = host::connect();
        let edit = editor(cx, "", true);
        cx.observe(&edit, |s, _, cx| {
            if s.ui.panel == "rename" {
                cx.notify()
            }
        })
        .detach();
        cx.spawn_in(window, async move |this, cx| {
            while let Ok((req, res)) = rx.recv().await {
                if this
                    .update_in(cx, |s, w, cx| s.receive(req, res, w, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        let project_filter = editor(cx, "Search projects", false);
        cx.observe(&project_filter, |_, _, cx| cx.notify()).detach();
        let search = editor(cx, "Search tasks", false);
        cx.observe(&search, |s, _, cx| {
            s.query(cx);
            cx.notify()
        })
        .detach();
        let mut s = Self {
            updater: update::Updater::start(cx),
            terminal: None,
            prefs: Default::default(),
            shortcut: preferences::Shortcut::update(preferences::CaptureAction::Load),
            panels: Default::default(),
            palette: Default::default(),
            preview: None,
            #[cfg(feature = "visual-check")]
            dock_height: px(149.),
            ui: chrome::Interface {
                reactions: std::fs::read(shun_services::profile_dir().join("chat-reactions.json"))
                    .ok()
                    .and_then(|v| serde_json::from_slice(&v).ok())
                    .unwrap_or_default(),
                width: motion::restored_width(window),
                ..Default::default()
            },
            mark: chrome::assistant_mark(cx),
            mark_accent: theme::accent(),
            mark_light: theme::light(),
            open_tools: Default::default(),
            expanded: Default::default(),
            selection: Default::default(),
            feedback: Default::default(),
            feed_focus: cx.focus_handle(),
            panel_focus: cx.focus_handle(),
            tx,
            tasks: vec![],
            selected: String::new(),
            turns: vec![],
            arrivals: HashMap::new(),
            sequence: None,
            drafts: HashMap::new(),
            pending: HashSet::new(),
            running: false,
            workbench: Default::default(),
            progress_clock: None,
            preview_presented: false,
            search,
            project_filter,
            edit,
            searching: false,
            sidebar: true,
            online: false,
            last_preferences_read: None,
            model: String::new(),
            error: HashSet::new(),
            logo: {
                let mut mark =
                    image::load_from_memory(include_bytes!("../../../resources/app-icon.png"))
                        .unwrap()
                        .thumbnail(128, 128)
                        .to_rgba8();
                for pixel in mark.pixels_mut() {
                    pixel.0.swap(0, 2);
                }
                Arc::new(RenderImage::new([image::Frame::new(mark)]))
            },
            exchange: None,
            scroll: ListState::new(0, ListAlignment::Top, px(250.)),
        };
        s.select(String::new(), window, cx);

        s
    }
    fn request(&self, op: &str) {
        let _ = self.tx.send(json!({"op":op,"id":self.selected}));
    }
    fn remeasure_turn(&self, index: usize) {
        let row = self.exchange.map_or(index, |start| index.min(start));
        if row < self.scroll.item_count() {
            self.scroll.remeasure_items(row..row + 1);
        }
    }

    fn select(&mut self, id: String, w: &mut Window, cx: &mut Context<Self>) {
        self.release_page();
        self.ui.panel = "";
        self.ui.meter = Value::Null;
        self.ui.project = Value::Null;
        self.ui.data = Value::Null;
        self.ui.failed = false;
        if self.searching {
            self.request("end-search")
        }
        self.searching = false;
        let initial = self.drafts.is_empty();
        if self.selected != id {
            self.terminal = None;
        }
        self.expanded.clear();
        self.open_tools.clear();
        self.selected = id;
        self.preview_presented = false;
        if let Some(task) = self.current() {
            let path = field(task, "workspace");
            let views = task["workspaceViews"].clone();
            let archived = task["archivedAt"].is_number();
            let page = task["pageSize"].as_u64().unwrap_or(5) as usize;
            let index = self
                .tasks
                .iter()
                .filter(|t| {
                    t["workspace"] == path
                        && t["archivedAt"].is_number() == archived
                        && t["purpose"].is_null()
                })
                .position(|t| t["id"] == self.selected)
                .unwrap_or(0);
            self.ui.project = views;
            if index >= page {
                let limit = self.ui.limits.entry((archived, path)).or_default();
                *limit = (*limit).max((index + 1).div_ceil(page) * page);
            }
        }

        self.selection = Default::default();
        self.feedback.codes.clear();
        self.turns.clear();
        self.exchange = None;
        self.arrivals.clear();
        self.sequence = None;
        self.running = false;
        self.progress_clock = None;
        self.scroll = ListState::new(0, ListAlignment::Top, px(250.));
        let placeholder = if self.personal() {
            "Message Shun…"
        } else {
            "Ask Shun anything…"
        };
        let draft = self.drafts.entry(self.selected.clone()).or_insert_with(|| {
            let draft = editor(cx, placeholder, true);
            cx.observe(&draft, |s, draft, cx| {
                if s.drafts.get(&s.selected) == Some(&draft) {
                    s.refresh_slash(cx)
                }
            })
            .detach();
            draft
        });
        draft.focus_handle(cx).focus(w, cx);
        self.reset_slash(cx);
        self.request(if initial {
            "list"
        } else if self.selected.is_empty() {
            "close"
        } else {
            "open"
        });
        cx.notify();
    }
    fn query(&mut self, cx: &App) {
        if !self.searching {
            return;
        }
        let text = self.search.read(cx).content.to_string();
        if self.ui.query.as_ref() == Some(&text) {
            return;
        }
        self.ui.query = Some(text.clone());
        self.ui.active = 0;
        self.ui.data = Value::Null;
        let _ = self.tx.send(json!({"op":"search","text":text}));
    }
    fn move_search(&mut self, step: isize, cx: &mut Context<Self>) {
        let n = self.matches().len();
        if n > 0 {
            self.ui.active = (self.ui.active as isize + step).rem_euclid(n as isize) as usize;
            cx.notify()
        }
    }
    fn search(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.release_page();
        self.ui.panel = "search";
        self.ui.active = 0;
        self.searching = true;
        self.ui.query = None;
        self.search.update(cx, |v, cx| v.reset(w, cx));
        self.search.focus_handle(cx).focus(w, cx);
        self.query(cx);
        cx.notify();
    }
    fn send(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.send_message(false, w, cx)
    }
    fn send_message(&mut self, queue: bool, w: &mut Window, cx: &mut Context<Self>) {
        if self.preview.is_some() {
            return;
        }
        if matches!(self.ui.panel, "rename" | "edit-memory") {
            if self.edit.read(cx).marked_range.is_none() {
                self.save_edit(false, cx)
            }
            return;
        }
        if self.searching {
            if let Some(t) = self.matches().get(self.ui.active) {
                self.select(field(t, "id"), w, cx)
            }
            return;
        }
        if !self.ui.panel.is_empty() {
            return;
        }
        if self.terminal.is_some() || self.accept_slash(w, cx) {
            return;
        }
        let draft = self.drafts[&self.selected].read(cx);
        if !self.online
            || self.searching
            || self
                .ui
                .files
                .get(&self.selected)
                .is_some_and(|f| f.loading > 0)
            || draft.marked_range.is_some()
            || (draft.content.trim().is_empty()
                && self
                    .ui
                    .files
                    .get(&self.selected)
                    .is_none_or(|f| f.items.is_empty()))
            || (!self.selected.is_empty() && self.sequence.is_none())
            || !self.pending.insert(self.selected.clone())
        {
            return;
        }
        self.error.remove(&self.selected);
        let op = if self.selected.is_empty() {
            "create"
        } else {
            "send"
        };
        let mode = if self.running {
            Some(
                if queue || self.ui.preferences["sendWhileRunning"] == "queue" {
                    "followUp"
                } else {
                    "interrupt"
                },
            )
        } else {
            None
        };
        let quote = self.ui.quotes.get(&self.selected);
        let mut text = draft.content.to_string();
        if let Some(quote) = quote {
            text = format!("> {}\n\n{text}", quote.replace('\n', "\n> "));
        }
        let _ = self
            .tx
            .send(json!({"op":op,"id":self.selected,"mode":mode,"skill":self.palette.selected.get(&self.selected),"text":text,"quote":quote,"files":self.ui.files.get(&self.selected).into_iter().flat_map(|f|f.items.iter().map(|i|&i.path)).collect::<Vec<_>>(),"workspace":self.ui.workspace}));
        cx.notify()
    }
    fn refresh_visible_change(w: &mut Window, _cx: &mut Context<Self>) {
        // A frame callback runs before paint. It cannot acknowledge presentation.
        w.refresh();
        #[cfg(target_os = "macos")]
        {
            plugin_host::invalidate_view(w);
            w.spawn(_cx, async move |cx| {
                // Settle the last frame even if the display link paused during arrival.
                cx.background_executor().timer(std::time::Duration::from_millis(340)).await;
                let _ = cx.update(|w, _| {
                    w.refresh();
                    plugin_host::invalidate_view(w);
                });
            }).detach();
        }
    }

    fn receive(&mut self, req: Value, mut result: Value, w: &mut Window, cx: &mut Context<Self>) {
        let id = field(&req, "id");
        let op = field(&req, "op");
        if op == "preferences" && result.is_object() && result["theme"].is_string() {
            if self.ui.preferences["language"] != result["language"] && !self.turns.is_empty() {
                self.scroll.remeasure_items(0..self.scroll.item_count());
            }
            self.ui.preferences = result.clone();
            theme::apply(&self.ui.preferences, w.appearance());
            self.shortcut = preferences::Shortcut::update(preferences::CaptureAction::Poll);
            cx.notify()
        }
        match op.as_str() {
            "palette" if id == self.selected => {
                self.palette.skills = result;
                cx.notify()
            }
            "devices" | "pair" | "connect" | "disconnect" | "forget" | "schedules" => {
                self.panel_result(&req, result, cx)
            }
            k if k.starts_with("schedule-") => self.panel_result(&req, result, cx),
            "project-review"
                if self.ui.panel == "project-delete" && req["target"] == self.ui.nav_id =>
            {
                self.panel_result(&req, result, cx)
            }
            "project-archive" | "project-restore" | "project-delete" => {
                self.request("list");
                if self.ui.nav_id == req["target"] && self.ui.panel.starts_with("project-") {
                    self.ui.saving = false;
                    if result.is_null() {
                        self.ui.failed = true
                    } else if result
                        .as_array()
                        .is_some_and(|ids| ids.iter().any(|id| id == &self.selected))
                    {
                        self.select(String::new(), w, cx)
                    } else {
                        self.close_panel(w, cx)
                    }
                }
            }
            "archive" | "restore" => {
                if result.is_null() {
                    if self.ui.nav_id == req["target"] {
                        self.ui.failed = true;
                        self.ui.saving = false
                    }
                } else {
                    self.request("list");
                    if req["target"] == self.selected {
                        self.select(String::new(), w, cx)
                    } else if self.ui.nav_id == req["target"]
                        && matches!(self.ui.panel, "task" | "actions")
                    {
                        self.close_panel(w, cx)
                    }
                }
            }
            "rename" | "delete" | "edit-memory" => {
                let active = self.ui.panel == op && req["target"] == self.ui.nav_id;
                if result.is_null() {
                    if active {
                        self.ui.failed = true;
                        self.ui.saving = false
                    }
                } else if op == "edit-memory" {
                    if active {
                        self.ui.data = result;
                        self.ui.panel = "memories";
                        self.ui.saving = false;
                    }
                } else {
                    self.request("list");
                    if op == "delete" && req["target"] == self.selected {
                        self.select(String::new(), w, cx)
                    } else if active {
                        self.close_panel(w, cx)
                    }
                }
            }
            "tool" if id == self.selected => {
                let key = (field(&req, "text"), field(&req, "target"));
                if let Some(entry) = self.open_tools.get_mut(&key) {
                    *entry = if result.is_null() {
                        json!({"unavailable":true})
                    } else {
                        result
                    };
                    if let Some(index) = self.turns.iter().position(|t| t["id"] == key.0) {
                        self.remeasure_turn(index);
                    }
                }
            }
            "logs" if self.ui.panel == op && req["target"] == self.ui.nav_id => {
                self.ui.failed = result.is_null();
                self.ui.data = result;
            }
            "preferences" | "publisher"
                if self.ui.panel == "settings" && req["generation"] == self.prefs.generation =>
            {
                self.ui.saving = false;
                self.ui.failed = result.is_null();
                if !self.ui.failed {
                    if op == "publisher" {
                        self.prefs.publisher = result;
                        self.prefs.unbind = false
                    } else if req["text"] == "import" {
                        if let Some(task) = result["id"].as_str() {
                            self.request("list");
                            self.select(task.to_owned(), w, cx)
                        }
                    } else if req["text"] != "export" {
                        self.prefs.values = result;
                        if matches!(req["text"].as_str(), Some("connection" | "deployment")) {
                            self.prefs.page = "providers";
                            self.prefs.form.clear();
                            self.request("model")
                        }
                    }
                }
            }
            "plugins" => self.hub_response(result, cx),
            "probe-model" if self.ui.panel == "settings" => {
                if let Some((p, m, record)) = &mut self.prefs.probe
                    && req["providerId"] == *p
                    && req["model"] == *m
                {
                    *record = if result.is_null() {
                        json!({"ok":false})
                    } else {
                        result
                    }
                }
            }
            "catalog" if self.ui.panel == "settings" => {
                self.ui.failed = result.is_null();
                self.prefs.catalog = result;
            }
            "discover" => {
                if result.is_array() {
                    self.request("model");
                }
                if req["providerId"] == self.prefs.connection
                    || (self.prefs.connection.is_empty()
                        && req["providerId"] == self.ui.config["providerId"])
                {
                    self.prefs.fetching = false;
                    self.prefs.discovery_error = if result["failure"] == "signin" {
                        Some(theme::tr(
                            "Sign in again to refresh models.",
                            "请重新登录后再刷新模型。",
                        ))
                    } else if !result.is_array() {
                        Some(theme::tr(
                            "Couldn’t refresh models. The previous list is still available.",
                            "刷新失败，已保留上次的模型列表。",
                        ))
                    } else {
                        self.prefs.discovered = result;
                        None
                    };
                }
            }
            "add-connection" | "remove-connection" => {
                if self.ui.panel == "settings" {
                    self.ui.saving = false;
                    self.ui.failed = result.is_null();
                    if result.is_object() {
                        self.prefs = preferences::Preferences {
                            page: "providers",
                            ..Default::default()
                        }
                    }
                }
                if result.is_object() {
                    self.model = field(&result, "model");
                    self.ui.config = result;
                    self.request("list");
                    if !self.selected.is_empty() {
                        self.request("open")
                    }
                }
            }
            "toggle-skill" | "install-skill" if self.ui.panel == "skills" => {
                self.ui.saving = false;
                if op == "install-skill" && !result.is_null() {
                    self.prefs.page = "";
                    self.edit.update(cx, |v, cx| v.reset(w, cx));
                    self.panel_focus.focus(w, cx)
                }
                self.ui.failed = result.is_null();
                if !self.ui.failed {
                    self.ui.data = result
                }
            }
            "workspace" | "review" if id == self.selected => {
                let failed = !result.is_object();
                if !failed {
                    #[cfg(target_os = "macos")]
                    if result["previewEnabled"] == true && plugin_host::has_page(&id) {
                        result["preview"] = json!(true);
                    }
                    self.ui.project = result;
                    if (self.ui.panel == "review" && self.ui.project["review"] != true)
                        || (self.ui.panel == "browse" && self.ui.project["files"] != true)
                        || (self.ui.panel == "browser-preview"
                            && self.ui.project["preview"] != true)
                    {
                        self.ui.panel = "";
                    }
                }
                if op == "review" && self.ui.panel == "review" {
                    self.ui.failed = failed || self.ui.project["changes"].is_null()
                }
                cx.notify()
            }
            "browser-preview" | "browse" | "patch"
                if id == self.selected && self.ui.panel == op =>
            {
                if op == "browser-preview" {
                    use base64::Engine;
                    self.panels.browser_frame = result
                        .get_mut("screenshot")
                        .map(Value::take)
                        .and_then(|s| {
                            base64::engine::general_purpose::STANDARD
                                .decode(s.as_str()?)
                                .ok()
                        })
                        .map(|bytes| Arc::new(Image::from_bytes(ImageFormat::Png, bytes)));
                }
                self.ui.failed = result.is_null();
                self.ui.data = result;
                cx.notify()
            }
            "stop-process" if self.ui.panel == "background" => {
                self.ui.failed = result.is_null();
                if !self.ui.failed {
                    self.ui.data = result
                }
            }
            "list" => {
                let online = result.is_array();
                // Task storage can come online before the desktop settings owner.
                // Retry the initial read without delaying the conversation list.
                let missing_preferences = self.ui.preferences.is_null()
                    && self
                        .last_preferences_read
                        .is_none_or(|at| at.elapsed().as_secs() >= 3);
                if online && (!self.online || missing_preferences) {
                    self.last_preferences_read = Some(Instant::now());
                    self.request("model");
                    let _ = self.tx.send(json!({"op":"preferences","text":"read"}));
                }
                let changed = online != self.online;
                self.online = online;
                if let Some(rows) = result.as_array() {
                    if let Some(row) = rows.iter().find(|t| t["id"] == self.selected) {
                        if let Some(old) = self.current() {
                            if old["workspace"] != row["workspace"] {
                                self.ui.panel = "";
                                self.ui.project = row["workspaceViews"].clone();
                                self.request("open");
                            } else if old["viewRevision"] != row["viewRevision"] {
                                if matches!(self.ui.panel, "browse" | "review") {
                                    self.open_workbench(cx)
                                }
                                self.request("workspace")
                            }
                        }
                        let stale = match row["sequence"].as_u64() {
                            Some(seq) => Some(seq) != self.sequence,
                            None => {
                                self.running
                                    || self.sequence.is_none()
                                    || self
                                        .tasks
                                        .iter()
                                        .find(|t| t["id"] == self.selected)
                                        .is_none_or(|old| old["updatedAt"] != row["updatedAt"])
                            }
                        };
                        if stale || row["activeRun"].is_string() != self.running {
                            self.request("update")
                        }
                    }
                    // Consume explicit terminal handoffs even when the sidebar is unchanged.
                    let handoff = shun_services::profile_dir().join("open-conversation");
                    if let Ok(target) = std::fs::read_to_string(&handoff) {
                        let _ = std::fs::remove_file(&handoff);
                        if rows.iter().any(|t| t["id"] == target) {
                            self.tasks = std::mem::take(result.as_array_mut().unwrap());
                            self.select(target, w, cx);
                            return;
                        }
                    }
                    if !changed && rows == &self.tasks {
                        return;
                    }
                    self.tasks = std::mem::take(result.as_array_mut().unwrap());
                    if changed && std::env::args().any(|arg| arg == "--probe") {
                        println!("tasks-ready {}", self.tasks.len());
                        #[cfg(feature = "visual-check")]
                        if !std::env::args().any(|a| a == "--stream-check")
                            && let Ok(path) = std::env::var("SHUN_FRAME")
                        {
                            w.on_next_frame(move |w, _| {
                                w.on_next_frame(move |w, _| {
                                    let frame = w.render_to_image().unwrap();
                                    frame.save(path).unwrap();
                                });
                            });
                        }
                        if let Some(id) = std::env::args()
                            .find_map(|a| a.strip_prefix("--open=").map(str::to_owned))
                        {
                            self.select(id, w, cx);
                        }
                    }
                } else if !changed {
                    return;
                }
            }
            "search" if self.searching && req["text"].as_str() == self.ui.query.as_deref() => {
                if result["pending"] == true {
                    cx.spawn(async move |this, cx| {
                        cx.background_executor()
                            .timer(std::time::Duration::from_millis(150))
                            .await;
                        let _ = this.update(cx, |s, _| {
                            if s.searching && s.ui.query.as_deref() == req["text"].as_str() {
                                let _ = s.tx.send(req);
                            }
                        });
                    })
                    .detach();
                }
                self.ui.failed = result["incomplete"] == true;
                let rows = result["rows"].take();
                if rows == self.ui.data {
                    return;
                }
                self.ui.data = rows;
                self.ui.active = self.ui.active.min(self.matches().len().saturating_sub(1));
            }
            "model" | "choose" if result.is_object() => {
                self.model = field(&result, "model");
                self.ui.config = result;
                if op == "choose" {
                    self.request("list");
                    if id == self.selected && !id.is_empty() {
                        self.request("open")
                    }
                }
            }
            "assistant" if result.is_string() && id == self.selected => {
                self.ui.assistant = result.as_str().unwrap().into();
                self.select(self.ui.assistant.clone(), w, cx)
            }
            "overview" | "skills" | "background"
                if self.ui.panel == op || (op == "overview" && self.ui.panel == "memories") =>
            {
                self.ui.failed = result.is_null();
                if req["runsOffset"].is_number() || req["memoriesOffset"].is_number() {
                    let (field, offset) = if req["runsOffset"].is_number() {
                        ("runs", "nextRunsOffset")
                    } else {
                        ("memories", "nextMemoriesOffset")
                    };
                    if req[if field == "runs" {
                        "runsOffset"
                    } else {
                        "memoriesOffset"
                    }] == self.ui.data[offset]
                        && !self.ui.failed
                    {
                        if let (Some(old), Some(new)) = (
                            self.ui.data[field].as_array_mut(),
                            result[field].as_array_mut(),
                        ) {
                            old.append(new)
                        }
                        self.ui.data[offset] = result[offset].take();
                    }
                } else {
                    self.ui.data = result;
                }
            }
            "choose" | "assistant" if result.is_null() => {
                self.error.insert(id);
            }

            "create" if result.is_string() => {
                let created = result.as_str().unwrap().to_owned();
                self.pending.remove("");
                if let Some(skill) = self.palette.selected.remove("") {
                    self.palette.selected.insert(created.clone(), skill);
                }
                if let Some(files) = self.ui.files.remove("") {
                    self.ui.files.insert(created.clone(), files);
                }
                self.ui.workspace.clear();
                self.pending.insert(created.clone());
                let draft = self.drafts.remove("").unwrap();
                self.drafts.insert(created.clone(), draft);
                if self.selected.is_empty() {
                    self.select(created.clone(), w, cx)
                }
                let _ = self.tx.send(
                    json!({"op":"send","id":created,"text":req["text"],"skill":req["skill"],"files":req["files"]}),
                );
            }
            "retry" => {
                self.pending.remove(&id);
                if result.is_null() {
                    self.error.insert(id.clone());
                } else if id == self.selected {
                    self.running = true;
                }
                if id == self.selected {
                    self.request("update");
                }
                self.request("list");
                cx.notify();
            }
            "create" | "send" => {
                self.pending.remove(&id);
                if result.is_null() {
                    self.error.insert(id);
                } else {
                    if let Some(files) = self.ui.files.get_mut(&id) {
                        files.sent(&req["files"])
                    }
                    if self.palette.selected.get(&id) == Some(&req["skill"]) {
                        self.palette.selected.remove(&id);
                    }
                    let original = field(&req, "text");
                    let draft_text = if let Some(quote) = req["quote"].as_str() {
                        if self.ui.quotes.get(&id).is_some_and(|q| q == quote) {
                            self.ui.quotes.remove(&id);
                            if let Some(draft) = self.drafts.get(&id) {
                                draft.update(cx, |input, cx| input.replying(false, cx));
                            }
                        }
                        original
                            .strip_prefix(&format!("> {}\n\n", quote.replace('\n', "\n> ")))
                            .unwrap_or(&original)
                    } else {
                        &original
                    };
                    if let Some(draft) = self.drafts.get(&id)
                        && draft_text == draft.read(cx).content.as_ref()
                    {
                        draft.update(cx, |v, cx| v.reset(w, cx))
                    }
                    if id == self.selected {
                        self.preview_presented = false;
                        self.running = true;
                        self.request("update")
                    }
                    self.request("list");
                }
            }
            "open" | "update" if id == self.selected => {
                if result.is_null() {
                    self.error.insert(id);
                    self.sequence = None;
                } else {
                    let from = result["from"].as_u64().unwrap_or(0) as usize;
                    if from > self.turns.len() {
                        self.request("open");
                        return;
                    }
                    let old_len = self.turns.len();
                    let pinned_question = self.exchange
                        .and_then(|i| self.turns.get(i))
                        .and_then(|t| t["id"].as_str())
                        .map(str::to_owned);
                    for (i, turn) in result["turns"].as_array().into_iter().flatten().enumerate() {
                        if op != "open" && i + from >= old_len {
                            self.arrivals.insert(field(turn, "id"), Instant::now());
                        }
                    }
                    self.arrivals.retain(|_, t| t.elapsed().as_millis() < 280);
                    self.turns.truncate(from);
                    self.turns.extend(
                        result["turns"]
                            .take()
                            .as_array_mut()
                            .map(std::mem::take)
                            .unwrap_or_default(),
                    );
                    for ((turn, target), data) in &mut self.open_tools {
                        if data["state"] == "running"
                            && self.turns[from..].iter().any(|t| t["id"] == *turn)
                        {
                            *data = Value::Null;
                            let _ = self.tx.send(
                                json!({"op":"tool","id":self.selected,"text":turn,"target":target}),
                            );
                        }
                    }
                    self.ui.meter = result["meter"].take();
                    if op == "open" || self.running && !result["activeRun"].is_string() {
                        self.request("workspace")
                    }
                    self.sequence = result["sequence"].as_u64();
                    if !self.running && result["activeRun"].is_string() {
                        self.preview_presented = false;
                    }
                    let finished = self.running && !result["activeRun"].is_string();
                    self.running = result["activeRun"].is_string();
                    if finished || (op == "update" && !self.running && from < self.turns.len()) {
                        Self::refresh_visible_change(w, cx);
                    }
                    if self.running && self.turns.iter().rev().any(|t| t["waiting"] == "now") {
                        self.progress_clock.get_or_insert_with(|| {
                            cx.spawn(async move |this, cx| {
                                loop {
                                    cx.background_executor()
                                        .timer(std::time::Duration::from_secs(1))
                                        .await;
                                    if this.update(cx, |_, cx| cx.notify()).is_err() {
                                        break;
                                    }
                                }
                            })
                        });
                    } else {
                        self.progress_clock = None;
                    }
                    #[cfg(feature = "visual-check")]
                    if std::env::args().any(|a| a == "--stream-check")
                        && let Ok(path) = std::env::var("SHUN_FRAME")
                    {
                        let seq = self.sequence.unwrap_or_default();
                        w.on_next_frame(move |w, cx| {
                            w.draw(cx).clear(cx);
                            let frame = w.render_to_image().unwrap();
                            let crop = image::imageops::crop_imm(
                                &frame,
                                frame.width() / 4,
                                frame.height() / 8,
                                frame.width() / 2,
                                frame.height() / 4,
                            )
                            .to_image();
                            std::thread::spawn(move || {
                                crop.save(format!("{path}.{seq}.png")).unwrap()
                            });
                        });
                    }
                    let old = self.scroll.item_count();
                    // Keep the newest question and reply in a single viewport-height row.
                    let previous = self.exchange;
                    let appended = self.turns.get(old_len..).unwrap_or_default();
                    let sent = appended
                        .iter()
                        .rposition(|t| t["role"] == "user")
                        .map(|offset| old_len + offset);
                    self.exchange = if self.personal() {
                        personal_exchange(&self.turns, pinned_question.as_deref(), sent, self.running)
                    } else {
                        let start = if op == "open" {
                            self.running.then(|| self.turns.iter().rposition(|t| t["role"] == "user")).flatten()
                        } else {
                            sent.or(previous)
                        };
                        start.filter(|&i| {
                            self.turns.get(i).is_some_and(|t| t["role"] == "user")
                                && !self.turns[i..].iter().any(|t| t["updateTask"].is_string())
                        })
                    };
                    let new = self.exchange.map_or(self.turns.len(), |i| i + 1);
                    if op == "open" {
                        self.scroll.reset(new);
                        self.scroll.set_follow_mode(FollowMode::Tail);
                        if std::env::args().any(|arg| arg == "--probe") {
                            println!("turns-ready {new}");
                            if let Some(key)=std::env::args().find_map(|a|match a.as_str(){"--files-panel"=>Some("browse"),"--git-panel"=>Some("review"),_=>None}){
                                self.panel(key,cx);
                            }
                            #[cfg(feature = "visual-check")]
                            if !std::env::args().any(|a| a == "--stream-check")
                                && let Ok(path) = std::env::var("SHUN_FRAME")
                            {
                                if std::env::args().any(|a| a == "--exercise")
                                    && std::env::args()
                                        .any(|a| a.strip_prefix("--open=") == Some(id.as_str()))
                                {
                                    visual::check(w, cx, path.clone());
                                }
                                if std::env::args().any(|a| a == "--delete-check") {
                                    self.ui.nav_id = id.clone();
                                    self.ui.panel = "delete";
                                }
                                if std::env::args().any(|a| a == "--usage") {
                                    self.ui.panel = "context";
                                }
                                if std::env::args().any(|a| a == "--collapsed") {
                                    self.sidebar = false;
                                }
                                if !std::env::args().any(|a| a == "--exercise") {
                                    cx.spawn_in(w, async move |this, cx| {
                                        if std::env::args().any(|a| a=="--exchange-check") {
                                            this.update_in(cx, |s,w,cx| {
                                                s.show_archive(true,w,cx);
                                                s.receive(json!({"op":"update","id":s.selected}), json!({
                                                    "from":s.turns.len(), "sequence":s.sequence,
                                                    "turns":[{"id":"question","role":"user","content":"好的"},
                                                        {"id":"reply","role":"assistant","content":"Reply"}]
                                                }),w,cx);
                                            }).unwrap();
                                        }
                                        if std::env::args().any(|a| a=="--rename-check") {
                                            cx.background_executor().timer(std::time::Duration::from_millis(600)).await;
                                            this.update_in(cx, |s,w,cx|{
                                                s.start_edit("rename",s.selected.clone(),"Demo 示例".into(),w,cx);
                                            }).unwrap();
                                            cx.update(|w,cx|w.draw(cx).clear(cx)).unwrap();
                                        }
                                        cx.background_executor().timer(std::time::Duration::from_millis(400)).await;
                                        if std::env::args().any(|a| a=="--rename-check"){
                                            cx.update(|w,cx|w.dispatch_keystroke(Keystroke::parse("a").unwrap(),cx)).unwrap();
                                            this.update_in(cx,|s,_,cx|{
                                                assert_eq!(s.ui.panel,"rename");
                                                assert_eq!(s.edit.read(cx).content.as_ref(),"Demo 示例a");
                                            }).unwrap();
                                        }
                                        let _ = cx.update(|w,cx|{
                                            w.draw(cx).clear(cx);
                                            w.render_to_image().unwrap().save(format!("{path}.session.png")).unwrap();
                                        });
                                        if std::env::args().any(|a| a=="--exchange-check") {
                                            cx.update(|w,cx| visual::click(w,cx,87.,187.)).unwrap();
                                            this.update_in(cx, |s,w,cx| {
                                                assert!(!s.ui.archived);
                                                let start = s.exchange.unwrap();
                                                assert_eq!(start + 2, s.turns.len());
                                                let text = "Content ".repeat(1800) + "END";
                                                s.receive(json!({"op":"update","id":s.selected}), json!({
                                                    "from":start+1, "sequence":s.sequence,
                                                    "turns":[{"id":"reply","role":"assistant","content":text}]
                                                }),w,cx);
                                                assert_eq!(s.exchange, Some(start));
                                            }).unwrap();
                                            cx.background_executor().timer(std::time::Duration::from_millis(400)).await;
                                            cx.update(|w,cx| {
                                                w.draw(cx).clear(cx);
                                                w.render_to_image().unwrap().save(format!("{path}.long.png")).unwrap();
                                            }).unwrap();
                                        }
                                    }).detach();
                                }
                            }
                        }
                    } else {
                        // Preserve the reader's anchor when a streamed message grows.
                        let dirty = from.min(previous.unwrap_or(from)).min(old.min(new));
                        self.scroll.remeasure_items(dirty..old.min(new));
                        if old != new {
                            self.scroll
                                .splice(old.min(new)..old, new.saturating_sub(old));
                        }
                        if sent.is_some() && (self.personal() || sent == self.exchange) {
                            self.scroll.set_follow_mode(FollowMode::Tail);
                        }
                    }
                }
            }
            "stop" if id == self.selected => {
                if result.is_null() {
                    self.error.insert(id);
                } else {
                    self.request("update")
                }
            }
            _ => return,
        }
        cx.notify();
    }
}
// The question owns the remaining viewport, including asynchronous task
// notices. Reopening the same feed can replace the entire projection.
fn personal_exchange(turns: &[Value], pinned: Option<&str>, sent: Option<usize>, running: bool) -> Option<usize> {
    let i = turns.iter().rposition(|t| t["role"] == "user")?;
    let retained = pinned.is_some() && turns[i]["id"].as_str() == pinned;
    (sent == Some(i) || retained || running).then_some(i)
}

#[::core::prelude::v1::test]
fn personal_question_survives_reply_updates_and_reprojection() {
    let mut turns = vec![json!({"role":"user","id":"one"})];
    assert_eq!(personal_exchange(&turns, None, None, false), None);
    assert_eq!(personal_exchange(&turns, None, Some(0), false), Some(0));
    turns.push(json!({"role":"assistant","id":"lookup"}));
    turns.push(json!({"role":"assistant","updateTask":"task"}));
    assert_eq!(personal_exchange(&turns, Some("one"), None, false), Some(0));
    turns.insert(0, json!({"role":"assistant","id":"earlier"}));
    assert_eq!(personal_exchange(&turns, Some("one"), None, false), Some(1));
    turns.push(json!({"role":"user","id":"two"}));
    assert_eq!(personal_exchange(&turns, Some("one"), Some(4), true), Some(4));
}

fn base_row(id: impl Into<ElementId>) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .gap(px(11.))
        .px(px(10.))
        .h(px(36.))
        .rounded(px(8.))
        .text_color(crate::theme::color(0xababab))
        .cursor_pointer()
}
fn row(id: impl Into<ElementId>) -> Stateful<Div> {
    base_row(id)
        .relative()
        .child(motion::hover_fill(8., 0.048))
        .hover(|s| s.text_color(crate::theme::color(0xe6e6e6)))
}
impl Render for Desktop {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let limit = motion::sidebar_limit(f32::from(w.viewport_size().width), self.rail_width());
        if self.ui.width > limit && (self.sidebar || self.ui.transition.is_some()) {
            self.sidebar = false;
            self.ui.transition = None;
            self.ui.resizing = None;
            self.ui.divider_hover = false;
        }
        if self.shortcut.reading()
            && (self.ui.panel != "settings"
                || self.prefs.page != "shortcuts"
                || !w.is_window_active())
        {
            self.shortcut = preferences::Shortcut::update(preferences::CaptureAction::Cancel);
        }
        if !matches!(
            self.ui.panel,
            "" | "search"
                | "projects"
                | "context"
                | "rename"
                | "edit-memory"
                | "schedules"
                | "plugins"
                | "skills"
                | "settings"
        ) && !self.panel_focus.is_focused(w)
        {
            self.panel_focus.focus(w, cx)
        }
        let previous_light = theme::light();
        theme::apply(&self.ui.preferences, w.appearance());
        if previous_light != theme::light() {
            self.shortcut = preferences::Shortcut::update(preferences::CaptureAction::Poll);
        }
        if self.mark_light != theme::light() || self.mark_accent != theme::accent() {
            self.mark = chrome::assistant_mark(cx);
            self.mark_accent = theme::accent();
            self.mark_light = theme::light();
        }
        #[cfg(target_os = "macos")]
        let plugin_width = self.mount_plugin(w,cx);
        #[cfg(not(target_os = "macos"))]
        let plugin_width = 0.;
        let workbench_open = self.has_rail()
            && match self.ui.panel {
                "review" => self.ui.project["review"] == true,
                "browse" => self.ui.project["files"] == true,
                _ => false,
            };
        if !workbench_open || !w.is_window_active() {
            self.workbench.release();
        }
        let plugin_width = if workbench_open {
            self.workbench_width(f32::from(w.viewport_size().width))
        } else {
            plugin_width
        };
        let hub = matches!(self.ui.panel, "plugins" | "skills");
        let personal = self.personal();
        let overlay = self.terminal.is_none()
            && !self.selected.is_empty()
            && !self.error.contains(&self.selected);
        let mut feed = div()
            .id("feed")
            .track_focus(&self.feed_focus)
            .on_action(cx.listener(|s, _: &editor::Copy, _, cx| s.selection.copy(&s.turns, &s.tasks, cx)))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|s, _, _, _| s.selection.finish()),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|s, _, _, _| s.selection.finish()),
            )
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_hidden();
        if self.selected.is_empty() || (personal && self.turns.is_empty()) {
            feed = feed.child(
                div().id("home-scroll").size_full().overflow_y_scroll().child(
                    div()
                        .min_h_full()
                        .py(px(12.))
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap(px(22.))
                        .when(!personal, |d| d.child(img(self.logo.clone()).size(px(56.))))
                        .child(
                            div()
                                .font_family("Shun Serif 520")
                                .text_size(px(38.))
                                .line_height(px(41.))
                                .child(if personal {
                                    theme::label("What's on your mind?")
                                } else {
                                    theme::label("What should we build?")
                                }),
                        ),
                ),
            );
        } else {
            let view = cx.entity();
            let measured = std::rc::Rc::new(std::cell::Cell::new(px(0.)));
            let height = measured.clone();
            let top = if personal { 96. } else { 0. };
            let bottom = if overlay { motion::FEED_FADE } else { 0. };
            feed = feed
                .relative()
                .child(
                    canvas(
                        move |bounds, _, _| measured.set(bounds.size.height),
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .inset_0(),
                )
                .child(
                    gpui::list(self.scroll.clone(), move |index, _, cx| {
                        let state = view.read(cx);
                        if state.exchange != Some(index) {
                            return transcript::turn(view.clone(), index, cx);
                        }
                        let end = state.turns.len();
                        div()
                            .w_full()
                            .min_h((height.get() - px(top + bottom)).max(px(0.)))
                            .when(!personal && index != 0, |d| d.pt(px(35.)))
                            .children((index..end).map(|i| transcript::turn(view.clone(), i, cx)))
                            .into_any_element()
                    })
                    .size_full()
                    .pb(px(bottom))
                    .pt(px(top)),
                );
        }
        let mut stage = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .items_center()
            .relative()
            .when(!personal, |d| d.child(self.header(w, cx, workbench_open)));
        let mut dock = div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .when(!overlay && self.terminal.is_none(), |d| d.pb(px(12.)))
            .relative()
            .child(feed);
        if self.error.contains(&self.selected) {
            dock = dock.child(theme::tr(
                "Shun couldn't complete this request. Check the task before retrying.",
                "请求未完成，请检查任务后重试。",
            ))
        }
        if let Some(panel) = &self.terminal {
            if !panel.full {
                stage = stage.child(dock);
            }
            stage = stage.child(self.terminal_panel(w, cx));
        } else {
            #[cfg(feature = "visual-check")]
            let view = cx.weak_entity();
            // Let flex lay out the feed and editor together, including soft wraps.
            let composer = div()
                .flex_none()
                .w_full()
                .flex()
                .justify_center()
                .when(!overlay, |d| d.pt(px(30.)))
                .when(overlay, |d| {
                    d.relative().pb(px(12.)).child(motion::dock_fade())
                });
            #[cfg(feature = "visual-check")]
            let composer = composer.child(
                canvas(
                    move |bounds, _, cx| {
                        let _ = view.update(cx, |s, _| s.dock_height = bounds.size.height);
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            );
            let composer = composer.child(
                div()
                    .w_full()
                    .max_w(px(876.))
                    .px(px(28.))
                    .flex()
                    .flex_col()
                    .child(self.composer_view(w, cx)),
            );
            stage = stage.child(dock.child(composer));
        }
        if personal {
            stage = stage.child(self.header(w, cx, workbench_open).absolute().top_0().left_0().h(px(68.)));
        }
        div()
            .relative()
            .size_full()
            .flex()
            .bg(crate::theme::color(0x141414))
            .text_color(crate::theme::color(0xe8e8e8))
            .when(cfg!(windows), |d| d.font(Font {
                fallbacks: Some(FontFallbacks::from_fonts(vec!["Microsoft YaHei UI".into(), "Microsoft YaHei".into()])),
                ..font("Segoe UI")
            }))
            .text_size(px(14.))
            .line_height(px(21.))
            .on_action(cx.listener(|s, _: &OpenSettings, w, cx| s.show_page("settings", w, cx)))
            .on_action(cx.listener(|s, _: &NewTask, w, cx| s.select(String::new(), w, cx)))
            .on_action(cx.listener(|s, _: &Search, w, cx| s.search(w, cx)))
            .on_action(cx.listener(|s, _: &SearchUp, _, cx| s.move_search(-1, cx)))
            .on_action(cx.listener(|s, _: &SearchDown, _, cx| s.move_search(1, cx)))
            .on_action(cx.listener(|s, _: &Submit, w, cx| s.send(w, cx)))
            .on_action(cx.listener(|s, _: &QueueMessage, w, cx| s.send_message(true, w, cx)))
            .on_action(cx.listener(|s, _: &Escape, w, cx| if !s.dismiss_slash(cx){s.close_panel(w, cx)}))
            .when(workbench_open, |d| d.child(self.divider_events(cx)))
            .on_mouse_move(cx.listener(|s, e: &MouseMoveEvent, w, cx| {
                if e.dragging() && s.prefs.slider.is_some(){s.update_temperature(e.position.x,cx)}
                if let Some(t) = &mut s.terminal
                    && let Some((height, y)) = t.drag
                    && e.dragging()
                {
                    t.height = (height + y - f32::from(e.position.y))
                        .clamp(180., (f32::from(w.viewport_size().height) - 96.).max(180.));
                    cx.notify()
                }
                if let Some(offset) = s.ui.resizing
                    && e.dragging()
                {
                    let max = motion::sidebar_limit(f32::from(w.viewport_size().width), s.rail_width());
                    s.ui.width = motion::clamp_width(f32::from(e.position.x) + offset).min(max.max(220.));
                    cx.notify()
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|s, _, _, cx| {
                    if s.prefs.slider.take().is_some(){
                        s.panel_request(json!({"op":"preferences","text":"set","target":{"key":"temperature","value":s.prefs.values["temperature"]}}),cx);
                    }
                    if s.ui.resizing.take().is_some() {
                        motion::save_width(s.ui.width);
                        cx.notify()
                    }
                    if let Some(t) = &mut s.terminal {
                        t.drag = None;
                    }
                }),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, _, _, cx| {
                    if s.ui.panel == "context" {
                        s.ui.panel = "";
                        cx.notify()
                    }
                }),
            )
            .children(self.animated_sidebar(w, cx))
            .child(if hub {
                self.hub(cx).when(chrome::integrated_caption(w), |d| d.mt(px(chrome::HEADER_HEIGHT)))
            } else if self.ui.panel == "schedules" {
                self.schedules_page(cx).when(chrome::integrated_caption(w), |d| d.mt(px(chrome::HEADER_HEIGHT)))
            } else {
                stage
            })
            .when(workbench_open,|d|d.child(self.workbench_panel(plugin_width,cx).when(chrome::integrated_caption(w), |d| d.mt(px(chrome::HEADER_HEIGHT))))).when(plugin_width > 0. && !workbench_open, |d| d.child(self.plugin_toolbar(plugin_width,cx)))
            .when(self.has_rail(), |d| d.child(self.project_rail(cx).when(chrome::integrated_caption(w), |r| r.mt(px(chrome::HEADER_HEIGHT)))))
            .when(workbench_open, |d| d.child(self.workbench_divider(plugin_width, cx)))
            .when(self.sidebar && self.ui.transition.is_none(), |d| d.child(self.divider(w,cx)))
            .when(self.ui.panel == "settings", |d| d.child(self.settings(w, cx)))
            .when(
                plugin_width == 0. && !hub && !matches!(self.ui.panel, "" | "context" | "settings" | "schedules"),
                |d| d.child(self.overlay(w, cx)),
            )
            .when_some(self.preview.as_ref(),|d,p|d.child(p.render(&self.panel_focus,w,cx)))
            .when(chrome::integrated_caption(w), |d| d.child(chrome::caption_buttons(w, self.preview.is_some())))
            .when(!self.feedback.copies.is_empty(), |d| {
                d.child(self.copy_toasts())
            })
    }
}

fn main() {
    #[cfg(target_os = "macos")]
    update::installer();
    #[cfg(not(target_os = "macos"))]
    if let Ok(exe) = std::env::current_exe() {
        let dir = shun_services::profile_dir();
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join("desktop-path"), exe.to_string_lossy().as_bytes());
    }
    let start = Instant::now();
    gpui_platform::application().run(move |cx: &mut App| {
        cx.text_system()
            .add_fonts(vec![
                std::borrow::Cow::Borrowed(include_bytes!("../fonts/serif-520.ttf")),
                std::borrow::Cow::Borrowed(include_bytes!("../fonts/serif-540.ttf")),
            ])
            .expect("Load bundled typography");
        editor::bind(cx);
        cx.bind_keys([
            KeyBinding::load("secondary-n", Box::new(NewTask), None, false, None, cx).unwrap(),
            KeyBinding::load("secondary-k", Box::new(Search), None, false, None, cx).unwrap(),
            KeyBinding::new("cmd-,", OpenSettings, None),
            KeyBinding::new("up", SearchUp, Some("TaskSearch")),
            KeyBinding::new("down", SearchDown, Some("TaskSearch")),
            KeyBinding::new("enter", Submit, None),
            KeyBinding::new("cmd-enter", QueueMessage, None),
            KeyBinding::new("ctrl-enter", QueueMessage, None),
            KeyBinding::new("escape", Escape, None),
            KeyBinding::load("secondary-q", Box::new(Quit), None, false, None, cx).unwrap(),
        ]);
        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        let bounds = Bounds::centered(None, size(px(1440.), px(920.)), cx);
        let idle_probe = cfg!(feature = "visual-check") && std::env::args().any(|a| a == "--idle-check");
        cx.open_window(
            WindowOptions {
                focus: !idle_probe,
                window_min_size: Some(size(px(motion::MIN_CHAT), px(420.))),
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("Shun".into()),
                    appears_transparent: true,
                    traffic_light_position: cfg!(target_os = "macos").then_some(point(px(16.), px(17.))),
                }),
                ..Default::default()
            },
            move |w, cx| {
                #[cfg(windows)]
                windows_input::install(w);
                let view = cx.new(|cx| Desktop::new(w, cx));
                #[cfg(feature = "visual-check")]
                if std::env::args().any(|a| a == "--composer-check") {
                    let input = view.read(cx).drafts[""].clone();
                    w.on_next_frame(move |w, cx| editor::verify(input, w, cx));
                }
                if !idle_probe && std::env::args().any(|a| a == "--probe") {
                    let editor = view.read(cx).drafts[""].clone();
                    w.on_next_frame(move |w, cx| {
                        #[cfg(feature = "visual-check")]
                        if !std::env::args().any(|a| a == "--stream-check")
                            && let Ok(path) = std::env::var("SHUN_FRAME")
                        {
                            let frame = w.render_to_image().unwrap();
                            frame.save(format!("{path}.first.png")).unwrap();
                            let scale = w.scale_factor();
                            let bright = |x: u32, y: u32, width: u32, height: u32| {
                                let px = |v: u32| (v as f32 * scale) as u32;
                                (px(y)..px(y + height))
                                    .flat_map(|y| (px(x)..px(x + width)).map(move |x| (x, y)))
                                    .filter(|&(x, y)| frame.get_pixel(x, y).0[0] > 110)
                                    .count()
                            };
                            assert!(bright(51, 93, 100, 36) > 40, "New task text is missing");
                            assert!(bright(21, 93, 28, 36) > 8, "New task icon is missing");
                        }
                        w.dispatch_keystroke(Keystroke::parse("x").unwrap(), cx);
                        if editor.read(cx).content.as_ref() == "x" {
                            w.on_next_frame(move |w, _| {
                                w.on_next_frame(move |w, cx| {
                                    println!("input-ready-ms {}", start.elapsed().as_millis());
                                    if editor.read(cx).content.as_ref() == "x" {
                                        editor.update(cx, |v, cx| v.reset(w, cx));
                                    }
                                })
                            });
                        } else {
                            eprintln!("input probe failed")
                        }
                    });
                }
                view
            },
        )
        .detach_and_log_err(cx);
        if !idle_probe { cx.activate(true); }
    });
}
