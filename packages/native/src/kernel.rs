use crate::text;
use anyhow::Result;
use serde_json::{Value as V, json};

pub type Update<'a> = dyn FnMut(&str, V) -> Result<()> + Send + 'a;
pub trait Host: Sync {
    fn emit(&self, event: V) -> Result<()>;
    fn user(&self, request: &V) -> Result<V>;
    async fn complete(&self, messages: &[V]) -> Result<V>;
    fn parallel(&self, name: &str) -> bool;
    async fn execute(&self, name: &str, args: &V, update: &mut Update<'_>) -> Result<String>;
    // Persist the entire round and decide delivery under the task ownership lock.
    fn checkpoint(&self, input: &str, messages: &[V], done: bool) -> Result<Option<V>>;
}
pub async fn drive(host: &impl Host, session: &mut Vec<V>, mut input: String) -> Result<()> {
    loop {
        let reply = host.complete(session).await?;
        let calls = reply["tool_calls"].as_array().cloned().unwrap_or_default();
        let start = session.len();
        session.push(reply);
        // A non-parallel tool is a barrier. Emit completions as they arrive,
        // but commit each group in model order. Dropping drive cancels all children.
        let mut rest = calls.as_slice();
        while !rest.is_empty() {
            let count = rest
                .iter()
                .take(6)
                .take_while(|c| host.parallel(text(&c["function"], "name")))
                .count()
                .max(1);
            let (batch, tail) = rest.split_at(count);
            let results =
                futures_util::future::try_join_all(batch.iter().map(|c| execute_call(host, c)))
                    .await?;
            session.extend(results);
            rest = tail;
        }
        let next = host.checkpoint(&input, &session[start..], calls.is_empty())?;
        input.clear();
        if let Some(q) = next {
            input = text(&q, "messageId").to_owned();
            session.push(host.user(&q)?);
            host.emit(
                json!({"type":"input-delivery","inputDelivery":{"messageId":q["messageId"],"state":"consumed"}}),
            )?
        } else if calls.is_empty() {
            return Ok(());
        }
    }
}

async fn execute_call(host: &impl Host, call: &V) -> Result<V> {
    let name = text(&call["function"], "name");
    let args = text(&call["function"], "arguments");
    let mut tool = json!({"id":call["id"],"name":name,"input":args,"state":"running"});
    host.emit(json!({"type":"tool","tool":tool}))?;
    let result = host
        .execute(name, &serde_json::from_str(args)?, &mut |field, value| {
            tool[field] = value;
            host.emit(json!({"type":"tool","tool":tool}))
        })
        .await;
    tool["state"] = json!(if result.is_ok() { "done" } else { "error" });
    let output = result
        .unwrap_or_else(|e| e.to_string())
        .chars()
        .take(64000)
        .collect::<String>();
    tool["output"] = json!(output);
    host.emit(json!({"type":"tool","tool":tool}))?;
    Ok(json!({"role":"tool","tool_call_id":call["id"],"content":output}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::Mutex, time::Duration};
    struct Fixture {
        events: Mutex<Vec<String>>,
        ready: tokio::sync::Notify,
        block: bool,
    }
    impl Host for Fixture {
        fn emit(&self, e: V) -> Result<()> {
            if e["type"] == "tool" {
                self.events.lock().unwrap().push(format!(
                    "{} {}",
                    text(&e["tool"], "id"),
                    text(&e["tool"], "state")
                ));
            }
            Ok(())
        }
        fn user(&self, q: &V) -> Result<V> {
            Ok(q.clone())
        }
        async fn complete(&self, m: &[V]) -> Result<V> {
            if !m.is_empty() {
                return Ok(json!({"role":"assistant","content":"done"}));
            }
            let calls = ["one", "two", "barrier", "three"]
                .map(|id| json!({"id":id,"function":{"name":id,"arguments":"{}"}}));
            Ok(json!({"role":"assistant","tool_calls":calls}))
        }
        fn parallel(&self, name: &str) -> bool {
            name != "barrier"
        }
        async fn execute(&self, name: &str, _: &V, _: &mut Update<'_>) -> Result<String> {
            if self.block {
                std::future::pending::<()>().await
            }
            match name {
                "one" => self.ready.notified().await,
                "two" => {
                    self.ready.notify_one();
                    anyhow::bail!("partial failure")
                }
                _ => {}
            }
            Ok(name.into())
        }
        fn checkpoint(&self, _: &str, m: &[V], done: bool) -> Result<Option<V>> {
            if !done {
                assert_eq!(m.len(), 5);
                assert_eq!(m[1]["tool_call_id"], "one");
                assert_eq!(m[2]["content"], "partial failure");
            }
            Ok(None)
        }
    }
    #[tokio::test]
    async fn parallel_completion_order_never_changes_transcript_or_crosses_barriers() {
        for block in [false, true] {
            let host = Fixture {
                block,
                events: Default::default(),
                ready: Default::default(),
            };
            let mut m = vec![];
            let run = tokio::time::timeout(
                Duration::from_millis(if block { 20 } else { 1000 }),
                drive(&host, &mut m, "id".into()),
            )
            .await;
            if block {
                assert!(run.is_err());
                assert_eq!(*host.events.lock().unwrap(), ["one running", "two running"]);
            } else {
                run.unwrap().unwrap();
                assert_eq!(
                    *host.events.lock().unwrap(),
                    [
                        "one running",
                        "two running",
                        "two error",
                        "one done",
                        "barrier running",
                        "barrier done",
                        "three running",
                        "three done"
                    ]
                );
                assert_eq!(m.last().unwrap()["content"], "done");
            }
        }
    }
}
