use serde_json::{Value, json};
use std::{
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

pub type Sender = mpsc::Sender<Value>;
pub type Reply = (Value, Value);

pub fn connect() -> (Sender, async_channel::Receiver<Reply>) {
    let (tx, rx) = mpsc::channel();
    let (out, replies) = async_channel::bounded(16);
    thread::spawn(move || {
        let mut session = shun_services::Runtime::new();
        let mut stream: Option<Value> = None;
        let mut sidebar = Instant::now() + Duration::from_secs(3);
        let mut next = sidebar;
        loop {
            let deadline = if stream.is_some() {
                next.min(sidebar)
            } else {
                sidebar
            };
            let req: Value =
                match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                    Ok(q) => q,
                    Err(mpsc::RecvTimeoutError::Timeout) if Instant::now() >= sidebar => {
                        json!({"op":"list"})
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => json!({"op":"update","id":stream}),
                    Err(_) => break,
                };
            // Model discovery can take seconds. Never block the transcript on it.
            if req["op"] == "discover" {
                let events = out.clone();
                session.discover(req["providerId"].clone(), move |result| {
                    let _ = events.send_blocking((req, result));
                });
                continue;
            }
            if req["op"] == "save-reactions" {
                let dir = shun_services::profile_dir();
                if let Ok(mut file) = tempfile::NamedTempFile::new_in(&dir)
                    && serde_json::to_writer(&mut file, &req["items"]).is_ok()
                {
                    let _ = file.persist(dir.join("chat-reactions.json"));
                }
                continue;
            }
            let result = session.request(&req).unwrap_or(Value::Null);
            match req["op"].as_str() {
                Some("close") => stream = None,
                Some("open" | "update") => {
                    stream = result["activeRun"].is_string().then(|| req["id"].clone());
                    let unchanged = req["op"] == "update"
                        && stream.is_some()
                        && result["turns"].as_array().is_some_and(Vec::is_empty);
                    next = Instant::now() + Duration::from_millis(if unchanged { 55 } else { 16 });
                    if unchanged {
                        continue;
                    }
                }
                Some("list") => {
                    let busy = result
                        .as_array()
                        .is_some_and(|rows| rows.iter().any(|r| r["activeRun"].is_string()));
                    sidebar = Instant::now() + Duration::from_millis(if busy { 700 } else { 3000 });
                }
                _ => {}
            }
            if out.send_blocking((req, result)).is_err() {
                break;
            }
        }
    });
    (tx, replies)
}
