use super::*;
struct Upload {
    task: String,
    name: String,
    size: usize,
    at: i64,
    bytes: Vec<u8>,
    ranges: Vec<std::ops::Range<usize>>,
}
#[derive(Default)]
pub struct Requests {
    replies: std::collections::VecDeque<(String, V, usize)>,
    offsets: HashMap<String, u64>,
    seen: Option<HashMap<String, u64>>,
    watch: Option<Vec<String>>,
    uploads: HashMap<String, Upload>,
}
fn keep(v: &V, keys: &str) -> V {
    let mut obj = json!({});
    for k in keys.split_whitespace() {
        if let Some(value) = v.get(k) {
            obj[k] = value.clone()
        }
    }
    obj
}
fn attachments(v: &V) -> Vec<V> {
    rows(v)
        .take(40)
        .map(|a| {
            let mut item = keep(a, "id kind name mimeType width height");
            item["sizeBytes"] = a["size"].clone();
            item
        })
        .collect()
}
fn meta(t: &V) -> V {
    let mut v = keep(t, "id purpose workspace title model createdAt updatedAt");
    v["status"] = json!(if t["activeRun"].is_string() {
        "running"
    } else if t["hasMessages"] == false {
        "idle"
    } else {
        "completed"
    });
    v["compacting"] = json!(false);
    v["activeRunId"] = json!(text(t, "activeRun"));
    v
}
fn phase(label: &str) -> V {
    let lower = label.to_lowercase();
    let kind = if ["plan", "think", "research", "inspect"]
        .iter()
        .any(|word| lower.contains(word))
    {
        "planning"
    } else if lower.contains("finish") || lower.contains("final") {
        "finishing"
    } else {
        "executing"
    };
    json!({"kind":kind,"label":label})
}
fn event(row: &V, offset: u64) -> V {
    let p = &row["payload"];
    let e = &p["event"];
    let run = &p["runId"];
    let (kind, data) = match (text(p, "type"), text(e, "type")) {
        ("checkpoint", _) => ("task.patch", json!({})),
        ("request", _) => (
            "run.started",
            json!({"runId":run,"messageId":p["messageId"],"text":p["text"],"startedAt":row["at"],"attachments":attachments(&p["attachments"])}),
        ),
        ("agent", "tool") if e["tool"]["fanout"].is_object() => (
            "turn.entry",
            json!({"turnId":run,"entry":{"type":"tool","id":e["tool"]["id"],"tool":timeline_tool(&e["tool"])}}),
        ),
        ("agent", "delta") => ("turn.delta", json!({"turnId":run,"delta":e["text"]})),
        ("agent", "phase" | "reasoning") => (
            "turn.patch",
            json!({"turnId":run,"patch":{"phase":phase(if e["type"]=="reasoning"{"Thinking"}else{text(e,"text")})}}),
        ),
        ("agent", "done" | "cancelled") => (
            "run.finished",
            json!({"runId":run,"status":"completed","completedAt":row["at"]}),
        ),
        ("agent", "error") => (
            "run.finished",
            json!({"runId":run,"status":"error","error":e["text"],"completedAt":row["at"]}),
        ),
        _ => ("invalidate", json!({})),
    };
    json!({"type":kind,"payload":data,"seq":row["seq"].as_u64().unwrap_or_default()+offset,"taskId":row["taskId"],"timestamp":row["at"]})
}
fn tool(a: &V) -> V {
    let mut v = keep(a, "id name state changed fanout");
    for k in ["input", "output", "diff"] {
        let s = if a[k].is_object() {
            a[k].to_string()
        } else {
            text(a, k).to_owned()
        };
        v[k] = json!(s.chars().take(24000).collect::<String>())
    }
    v["attachments"] = json!(attachments(&a["attachments"]));
    v
}
// The mobile timeline is rendered at launch, including offline cache restores.
// The on-demand tool record has a separate shape containing input and diff.
fn timeline_tool(a: &V) -> V {
    let (category, title, _, target) = display::details(a);
    let name = text(a, "name");
    let state = match text(a, "state") {
        "running" => "running",
        "error" => "error",
        _ => "done",
    };
    let (key, icon) = match name {
        "web_search" | "web_read" | "research_fanout" => (name, "search"),
        "bash" | "run" => ("command", "terminal"),
        "read" | "read_pdf" => ("read", "file"),
        "grep" | "find" | "search" => ("search", "search"),
        "attachment_view" | "attachment_read" => ("attachment", "attachment"),
        _ if category == "change" => ("change", "edit"),
        _ if category == "research" => (name, "search"),
        _ => (name, "generic"),
    };
    let target = target
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(320)
        .collect::<String>();
    let mut v = keep(a, "id name state fanout");
    v["presentation"] = json!({"key":format!("tool.{key}.{state}"),"args":{},"fallbackTitle":title,"fallbackDetail":target,"semanticIcon":icon});
    v["summary"] = json!(target);
    v["startedAt"] = json!(
        a["startedAt"]
            .as_u64()
            .or_else(|| a["fanout"]["startedAt"].as_u64())
            .unwrap_or_default()
    );
    v["output"] = json!(text(a, "output").chars().take(24000).collect::<String>());
    v["attachments"] = json!(attachments(&a["attachments"]));
    v
}
fn page(v: &V, p: &V, base: u64) -> V {
    let mut result = meta(&v["task"]);
    let before = text(p, "beforeTurnId");
    let mut items = vec![];
    let mut bytes = 0;
    let all = rows(&v["turns"])
        .take_while(|t| before.is_empty() || t["id"] != before)
        .collect::<Vec<_>>();
    for t in all
        .iter()
        .rev()
        .take(p["turnLimit"].as_u64().unwrap_or(24).clamp(1, 64) as usize)
    {
        let mut item = keep(t, "id role startedAt completedAt error backgroundUpdate");
        if t["error"] == true {
            item["role"] = json!("error")
        }
        if let Some(label) = t["phase"].as_str().filter(|s| !s.is_empty()) {
            item["phase"] = phase(label)
        }
        item["content"] = json!(text(t, "content").chars().take(70000).collect::<String>());
        item["attachments"] = json!(attachments(&t["attachments"]));
        item["timeline"] = V::Array(
            rows(&t["timeline"])
                .rev()
                .take(40)
                .enumerate()
                .filter_map(|(n,e)| match text(e, "type") {
                    "text" => {
                       let i=t["timeline"].as_array()?.len()-1-n;
                       Some(json!({"id":format!("{}-text-{i}",text(t,"id")),"type":"text","text":text(e,"text")}))
                    },
                    "tool" if e["tool"]["id"].is_string() && e["tool"]["name"].is_string() => {
                        Some(json!({"type":"tool","id":e["tool"]["id"],"tool":timeline_tool(&e["tool"])}))
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect(),
        );
        if item.to_string().len() > 380000 {
            item["timeline"] = json!([])
        }
        bytes += item.to_string().len();
        if !items.is_empty() && bytes > 550000 {
            break;
        }
        items.push(item)
    }
    items.reverse();
    let more = items.len() < all.len();
    result["history"] = json!({"hasMore":more,"cursor":items.first().map(|t|&t["id"])});
    result["turns"] = V::Array(items);
    result["taskId"] = v["task"]["id"].clone();
    result["latestSeq"] = json!(base + v["sequence"].as_u64().unwrap_or_default());
    result["approvals"] = json!([]);
    result["queue"] = json!([]);
    result
}
async fn message(kind: &str, p: &V, id: &str) -> Result<V> {
    let mode = match kind {
        "task.message.interrupt" => Some("interrupt"),
        "task.message.enqueue" => Some("followUp"),
        _ => None,
    };
    let a = rows(&p["attachments"])
        .map(|a| &a["id"])
        .collect::<Vec<_>>();
    let v=call(if mode.is_some(){"task.input"}else{"task.send"},json!({"taskId":id,"text":p["text"],"mode":mode,"runId":p["runId"],"messageId":p["messageId"],"attachments":a})).await?;
    Ok(
        json!({"accepted":true,"runId":v["runId"],"duplicate":v["duplicate"],"queueItemId":v["messageId"]}),
    )
}
impl Requests {
    fn offset(&mut self, id: &str) -> u64 {
        if !safe(id) {
            return 0;
        }
        *self.offsets.entry(id.to_string()).or_insert_with(|| {
            [data().join("task-events"), root().join("service/events")]
                .iter()
                .filter_map(|dir| {
                    use std::io::{Read, Seek, SeekFrom};
                    let mut f = fs::File::open(dir.join(format!("{id}.jsonl"))).ok()?;
                    let n = f.metadata().ok()?.len();
                    f.seek(SeekFrom::Start(n.saturating_sub(4_000_000))).ok()?;
                    let mut bytes = vec![];
                    f.read_to_end(&mut bytes).ok()?;
                    bytes
                        .rsplit(|b| *b == b'\n')
                        .find_map(|s| serde_json::from_slice::<V>(s).ok()?["seq"].as_u64())
                })
                .max()
                .unwrap_or_default()
        })
    }
    pub async fn push(&mut self, online: bool) -> Result<Vec<V>> {
        let list = call("task.list", json!({})).await?;
        let mut out = vec![];
        let mut next = HashMap::new();
        for t in rows(&list) {
            let id = text(t, "id");
            let seq = t["sequence"].as_u64().unwrap_or_default();
            if let Some(map) = &self.seen {
                let last = map.get(id).copied().unwrap_or_default();
                if last < seq {
                    let base = self.offset(id);
                    let diff = call("task.events", json!({"taskId":id,"after":last})).await?;
                    for row in rows(&diff["events"]) {
                        let e = event(row, base);
                        if matches!(text(&e, "type"), "invalidate" | "turn.delta" | "turn.patch")
                            && (!online
                                || self
                                    .watch
                                    .as_ref()
                                    .is_some_and(|w| !w.iter().any(|x| x == id)))
                        {
                            continue;
                        }
                        out.push(json!({"kind":"push","event":e}))
                    }
                }
            }
            next.insert(id.to_owned(), seq);
        }
        self.seen = Some(next);
        Ok(out)
    }
    pub fn offline(&mut self) {
        self.watch = None;
    }
    pub async fn reply(&mut self, request: &V) -> V {
        let id = text(request, "id");
        if let Some((_, response, _)) = self.replies.iter().find(|(key, _, _)| key == id) {
            return response.clone();
        }
        let data = match self
            .handle(text(request, "kind"), &request["payload"])
            .await
        {
            Ok(v) => json!({"ok":true,"data":v}),
            Err(_) => {
                json!({"ok":false,"error":{"code":"INTERNAL","message":"Shun could not complete this action."}})
            }
        };
        let response = json!({"id":id,"kind":request["kind"],"payload":data});
        // A reconnect can repeat a request with a fresh transport sequence.
        let bytes = response.to_string().len();
        self.replies
            .push_back((id.to_owned(), response.clone(), bytes));
        let mut total = self.replies.iter().map(|r| r.2).sum::<usize>();
        while self.replies.len() > 512 || total > 2_000_000 {
            if let Some((_, _, size)) = self.replies.pop_front() {
                total -= size;
            } else {
                break;
            }
        }
        response
    }
    async fn handle(&mut self, k: &str, p: &V) -> Result<V> {
        let id = text(p, "taskId");
        let target = json!({"taskId":id});
        let ok = json!({"accepted":true});
        match k {
            "task.watch" => {
                let ids = rows(&p["taskIds"])
                    .map(|x| x.as_str().unwrap_or("").to_string())
                    .collect::<Vec<_>>();
                ensure!(
                    ids.len() <= 16 && ids.iter().all(|id| safe(id)),
                    "Invalid watch"
                );
                let n = ids.len();
                self.watch = Some(ids);
                Ok(json!({"watching":n}))
            }
            "tasks.list" => Ok(V::Array(
                rows(&call("task.list", json!({})).await?)
                    .map(meta)
                    .collect(),
            )),
            "assistant.open" => Ok(keep(&call(k, json!({})).await?, "id")),
            "assistant.overview" => {
                let mut v = call(k, keep(p, "limit memoriesOffset runsOffset")).await?;
                for s in v["schedules"].as_array_mut().into_iter().flatten() {
                    *s = keep(s, "id name status nextRunAt lastRunAt lastStatus")
                }
                Ok(v)
            }
            "assistant.memory.update" => {
                call(k, keep(p, "id text remove")).await?;
                Ok(ok)
            }
            "skills.list" => Ok(V::Array(
                rows(&call("skill.list", target).await?)
                    .filter(|s| s["enabled"] == true)
                    .map(|s| keep(s, "id name description origin"))
                    .collect(),
            )),
            "models.list" | "providers.select" | "task.model" => {
                let c = call("configuration", json!({})).await?;
                let v = display::models(&c);
                let mut providers = vec![];
                for item in rows(&v["connections"]) {
                    providers.push(json!({"id":item["id"],"name":item["name"],"models":item["deployments"],"endpoint":item["address"]}))
                }
                let selected = if k == "providers.select" {
                    &p["providerId"]
                } else {
                    &c["providerId"]
                };
                let models = providers
                    .iter()
                    .find(|s| s["id"] == *selected)
                    .map(|s| &s["models"])
                    .unwrap_or(&V::Null);
                if k == "models.list" {
                    return Ok(
                        json!({"providers":providers,"models":models,"selected":c["model"],"selectedProvider":selected}),
                    );
                }
                let mut q = json!({"providerId":selected,"model":models[0]["id"]});
                if k == "task.model" {
                    ensure!(rows(models).any(|m| m["id"] == p["model"]), "Unknown model");
                    q["taskId"] = json!(id);
                    q["model"] = p["model"].clone();
                }
                ensure!(q["model"].is_string(), "No model");
                call("model.select", q).await?;
                Ok(ok)
            }
            "task.create" => {
                let mut task = call(k, keep(p, "workspace")).await?;
                if p["initialMessage"]["text"].is_string() {
                    task["activeRun"] =
                        message("task.message.send", &p["initialMessage"], text(&task, "id"))
                            .await?["runId"]
                            .take()
                }
                Ok(meta(&task))
            }
            "task.snapshot" | "task.history" | "task.tool" | "task.images" => {
                let v = call("task.snapshot", target).await?;
                if k == "task.tool" {
                    return Ok(tool(
                        rows(&v["turns"])
                            .flat_map(|t| rows(&t["tools"]))
                            .find(|a| a["id"] == p["toolId"])
                            .context("Unknown tool")?,
                    ));
                }
                if k == "task.images" {
                    let mut images = vec![];
                    for t in rows(&v["turns"]) {
                        for entry in std::iter::once(t).chain(rows(&t["tools"])) {
                            for a in attachments(&entry["attachments"]) {
                                if a["kind"] == "image" && images.len() < 200 {
                                    images.push(a)
                                }
                            }
                        }
                    }
                    return Ok(json!({"taskId":id,"images":images}));
                }
                Ok(page(&v, p, self.offset(id)))
            }
            "task.events" => {
                let base = self.offset(id);
                let after = p["afterSeq"].as_u64().unwrap_or_default();
                let v = call(k, json!({"taskId":id,"after":after.saturating_sub(base)})).await?;
                let mut events = vec![];
                let mut bytes = 0;
                for row in rows(&v["events"]) {
                    let e = event(row, base);
                    bytes += e.to_string().len();
                    if !events.is_empty() && bytes > 524288 {
                        break;
                    }
                    events.push(e)
                }
                Ok(
                    json!({"taskId":id,"afterSeq":after,"events":events,"hasMore":events.len()<rows(&v["events"]).count()}),
                )
            }
            "task.rename" | "task.archive" | "task.restore" | "task.delete" => {
                call(k,json!({"taskId":id,"title":text(p,"title").trim().chars().take(120).collect::<String>()})).await?;
                Ok(ok)
            }
            "task.run.cancel" => {
                call("task.stop", target).await?;
                Ok(ok)
            }
            "task.message.send" | "task.message.enqueue" | "task.message.interrupt" => {
                message(k, p, id).await
            }
            "workspaces.browse" | "workspace.mkdir" => {
                let dir = if text(p, "path").is_empty() {
                    std::env::home_dir().context("Home directory")?
                } else {
                    PathBuf::from(text(p, "path"))
                }
                .canonicalize()?;
                if k == "workspace.mkdir" {
                    let name = text(p, "name").trim();
                    ensure!(
                        !name.is_empty()
                            && name.len() <= 128
                            && !name.starts_with('.')
                            && !name.contains(['/', '\\', ':']),
                        "Invalid name"
                    );
                    fs::create_dir(dir.join(name))?
                }
                let mut entries = vec![];
                for e in fs::read_dir(&dir)?.flatten() {
                    let name = e.file_name().to_string_lossy().to_string();
                    if !name.starts_with('.') && e.file_type()?.is_dir() {
                        entries.push(json!({"path":e.path(),"name":name}))
                    }
                }
                entries.sort_by_key(|e| text(e, "name").to_lowercase());
                let truncated = entries.len() > 250;
                entries.truncate(250);
                Ok(
                    json!({"path":dir,"parent":dir.parent(),"entries":entries,"truncated":truncated}),
                )
            }
            "attachment.upload.begin" => {
                self.uploads.retain(|_, u| now() - u.at < 600000);
                let size = p["size"].as_u64().unwrap_or_default() as usize;
                ensure!(
                    (1..=20000000).contains(&size) && self.uploads.len() < 4 && safe(id),
                    "Invalid upload"
                );
                let key = uid();
                self.uploads.insert(
                    key.clone(),
                    Upload {
                        task: id.into(),
                        name: text(p, "name").into(),
                        size,
                        at: now(),
                        bytes: vec![],
                        ranges: vec![],
                    },
                );
                Ok(json!({"uploadId":key,"chunkSize":196608}))
            }
            "attachment.upload.abort" => {
                self.uploads.remove(text(p, "uploadId"));
                Ok(json!({"aborted":true}))
            }
            "attachment.upload.chunk" => {
                let u = self
                    .uploads
                    .get_mut(text(p, "uploadId"))
                    .context("Unknown upload")?;
                let bytes = B64.decode(text(p, "data"))?;
                let index = p["index"].as_u64().context("Invalid chunk")? as usize;
                ensure!(
                    !bytes.is_empty() && bytes.len() <= 196608 && index <= u.ranges.len(),
                    "Invalid chunk"
                );
                if index == u.ranges.len() {
                    let start = u.bytes.len();
                    ensure!(
                        start + bytes.len() <= u.size && index < 4096,
                        "Invalid chunk"
                    );
                    u.bytes.extend(bytes);
                    u.ranges.push(start..u.bytes.len());
                } else {
                    ensure!(u.bytes[u.ranges[index].clone()] == bytes, "Chunk mismatch")
                }
                Ok(json!({"received":u.bytes.len()}))
            }
            "attachment.upload.complete" => {
                let u = self
                    .uploads
                    .remove(text(p, "uploadId"))
                    .context("Unknown upload")?;
                ensure!(u.bytes.len() == u.size, "Incomplete upload");
                call(
                    "attachment.add",
                    json!({"taskId":u.task,"name":u.name,"data":STANDARD.encode(u.bytes)}),
                )
                .await
            }
            _ => bail!("Unknown device request"),
        }
    }
}

#[test]
fn mobile_snapshot_keeps_required_render_fields_and_separates_detail() {
    let a = json!({"id":"tool1","name":"web_search","state":"done","input":{"queries":["one","two"]},"output":"result"});
    let v = json!({"task":{"id":"t"},"turns":[{"role":"assistant","id":"a","phase":"Thinking","timeline":[{"type":"text","text":"first"},{"type":"tool","tool":a},{"type":"text","text":"last"}]}]});
    let r = page(&v, &json!({}), 0);
    let t = &r["turns"][0];
    assert_eq!(t["phase"]["kind"], "planning");
    assert_eq!(t["timeline"][0]["id"], "a-text-0");
    assert_eq!(t["timeline"][2]["id"], "a-text-2");
    let entry = &t["timeline"][1]["tool"];
    assert_eq!(entry["presentation"]["key"], "tool.web_search.done");
    assert_eq!(entry["presentation"]["semanticIcon"], "search");
    assert!(entry["presentation"]["args"].is_object());
    assert!(entry["startedAt"].is_number());
    assert!(entry.get("input").is_none());
    assert!(tool(&a)["input"].is_string());
    for name in [
        "read",
        "bash",
        "run",
        "web_read",
        "research_fanout",
        "other",
    ] {
        let item = timeline_tool(&json!({"id":"a","name":name,"state":"running"}));
        assert!(item["presentation"]["fallbackTitle"].is_string());
        assert!(item["presentation"]["semanticIcon"].is_string());
    }
}

#[test]
fn live_research_and_snapshot_share_line_progress() {
    let progress = json!({"unit":"queries","startedAt":11,"running":true,"done":1,"failed":0,
        "lines":[{"question":"one","state":"done","seconds":0.2},{"question":"two","state":"running"}]});
    let tool = json!({"id":"web1","name":"web_search","state":"running","fanout":progress});
    let entry = json!({"type":"tool","tool":tool});
    let live = event(
        &json!({"taskId":"t","seq":8,"at":25,"payload":{"type":"agent","runId":"a","event":entry}}),
        0,
    );
    let v = json!({"task":{"id":"t"},"turns":[{"role":"assistant","id":"a","timeline":[entry]}]});
    let snapshot = page(&v, &json!({}), 0);
    assert_eq!(live["type"], "turn.entry");
    assert_eq!(
        live["payload"]["entry"],
        snapshot["turns"][0]["timeline"][0]
    );
    assert_eq!(live["payload"]["entry"]["tool"]["fanout"], progress);
}
