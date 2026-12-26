use crate::text;
use anyhow::Result;
use futures_util::{StreamExt, TryStreamExt, stream};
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
        let calls = reply["tool_calls"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        let done = calls.is_empty();
        let results = execute_calls(host, calls).await?;
        let start = session.len();
        session.push(reply);
        session.extend(results);
        let next = host.checkpoint(&input, &session[start..], done)?;
        input.clear();
        if let Some(q) = next {
            input = text(&q, "messageId").to_owned();
            session.push(host.user(&q)?);
            host.emit(
                json!({"type":"input-delivery","inputDelivery":{"messageId":q["messageId"],"state":"consumed"}}),
            )?
        } else if done {
            return Ok(());
        }
    }
}

// Poll only task-owned futures. A slow read occupies one slot, never the
// whole queue. Exclusive calls fence both sides of a parallel group.
async fn execute_calls(host: &impl Host, mut calls: &[V]) -> Result<Vec<V>> {
    let mut results = vec![V::Null; calls.len()];
    let mut offset = 0;
    while !calls.is_empty() {
        let count = calls
            .iter()
            .take_while(|c| host.parallel(text(&c["function"], "name")))
            .count()
            .max(1);
        let (group, rest) = calls.split_at(count);
        if count == 1 {
            results[offset] = execute_call(host, &group[0]).await?;
        } else {
            let mut pending = stream::iter(
                group
                    .iter()
                    .enumerate()
                    .map(|(i, call)| async move {
                        execute_call(host, call).await.map(|result| (i, result))
                    })
                    .collect::<Vec<_>>(),
            )
            .buffer_unordered(10);
            while let Some((i, result)) = pending.try_next().await? {
                results[offset + i] = result;
            }
        }
        calls = rest;
        offset += count;
    }
    Ok(results)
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
    let failed = result.is_err();
    let raw = result.unwrap_or_else(|e| e.to_string());
    let mut chars = raw.chars();
    let output: String = chars.by_ref().take(64000).collect();
    let truncated = chars.next().is_some();
    let mut receipt = json!({"role":"tool","tool_call_id":call["id"],"content":output});
    if failed {
        receipt["failed"] = json!(true);
    }
    if truncated {
        receipt["truncated"] = json!(true);
        tool["truncated"] = json!(true);
    }
    tool["output"] = json!(output);
    host.emit(json!({"type":"tool","tool":tool}))?;
    Ok(receipt)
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
                "long" => return Ok("字".repeat(64001)),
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
                assert_eq!(m[2]["failed"], true);
                assert!(m[1].get("failed").is_none());
            }
            Ok(None)
        }
    }
    #[tokio::test]
    async fn incomplete_output_has_explicit_status() {
        let host = Fixture {
            block: false,
            events: Default::default(),
            ready: Default::default(),
        };
        let result = execute_call(
            &host,
            &json!({"id":"x","function":{"name":"long","arguments":"{}"}}),
        )
        .await
        .unwrap();
        assert_eq!(result["truncated"], true);
        assert_eq!(text(&result, "content").chars().count(), 64000);
    }
    #[tokio::test]
    async fn a_free_slot_admits_the_next_read_before_the_slowest_finishes() {
        let host = Fixture {
            block: false,
            events: Default::default(),
            ready: Default::default(),
        };
        let ids = [
            "one", "a", "b", "c", "d", "e", "f", "g", "h", "i", "two", "barrier",
        ];
        let calls = ids.map(|id| json!({"id":id,"function":{"name":id,"arguments":"{}"}}));
        // Only the eleventh call releases the first one.
        let results = tokio::time::timeout(Duration::from_secs(2), execute_calls(&host, &calls))
            .await
            .unwrap()
            .unwrap();
        for (result, id) in results.iter().zip(ids) {
            assert_eq!(result["tool_call_id"], id);
        }
        let events = host.events.lock().unwrap();
        assert!(events.ends_with(&[
            "one done".into(),
            "barrier running".into(),
            "barrier done".into()
        ]));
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
