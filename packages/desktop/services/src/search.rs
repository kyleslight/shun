use super::*;
use std::sync::{Arc, Mutex};
pub struct Search {
    query: String,
    state: Arc<Mutex<V>>,
    job: tokio::task::JoinHandle<()>,
}
impl Drop for Search {
    fn drop(&mut self) {
        self.job.abort()
    }
}
pub fn run(slot: &mut Option<Search>, query: &str, tasks: &V) -> V {
    if let Some(s) = slot
        && s.query == query
    {
        return s.state.lock().unwrap().clone();
    }
    let q = query.trim().to_lowercase();
    let mut found = vec![];
    let mut rest = vec![];
    for t in rows(tasks).filter(|t| t["archivedAt"].is_null()) {
        let row = json!({"id":t["id"],"workspace":t["workspace"],"title":t["title"],"updatedAt":t["updatedAt"]});
        if text(t, "title").to_lowercase().contains(&q) {
            found.push(row);
            if found.len() == 9 {
                break;
            }
        } else {
            rest.push(row)
        }
    }
    let state = Arc::new(Mutex::new(
        json!({"rows":found,"pending":found.len()<9&&!rest.is_empty()}),
    ));
    let out = state.clone();
    let job = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(180)).await;
        for mut row in rest {
            if found.len() >= 9 {
                break;
            }
            let Ok(snapshot) = call("task.snapshot", json!({"taskId":row["id"]})).await else {
                out.lock().unwrap()["incomplete"] = json!(true);
                continue;
            };
            for t in rows(&snapshot["turns"]).rev() {
                let content = text(t, "content");
                let lower = content.to_lowercase();
                if let Some(i) = lower.find(&q) {
                    row["excerpt"] = json!(
                        content
                            .chars()
                            .skip(lower[..i].chars().count().saturating_sub(30))
                            .take(110)
                            .collect::<String>()
                    );
                    found.push(row);
                    out.lock().unwrap()["rows"] = json!(found);
                    break;
                }
            }
        }
        out.lock().unwrap()["pending"] = json!(false);
    });
    *slot = Some(Search {
        query: query.into(),
        state: state.clone(),
        job,
    });
    state.lock().unwrap().clone()
}
