// Request encoding only. Session ownership, transcript and executable tools
// remain with the caller. A changing prefix invalidates dependent revisions.
use super::*;
use ring::digest::{Context as Digest, SHA256};
use std::collections::BTreeMap;

fn fingerprint(value: &V) -> String {
    B64.encode(ring::digest::digest(
        &SHA256,
        &serde_json::to_vec(value).unwrap(),
    ))
}
fn inventory(tools: &V) -> BTreeMap<String, V> {
    tools
        .as_array()
        .into_iter()
        .flatten()
        .map(|t| (text(&t["function"], "name").to_owned(), t.clone()))
        .collect()
}
fn encode(body: &mut V, prior: &V) -> V {
    let input = body["messages"].as_array_mut().unwrap();
    let root = fingerprint(&input[1]);
    let old = prior["version"] == 1
        && prior["root"] == root
        && prior["system"]["role"] == "system"
        && prior["tools"].is_array()
        && prior["revisions"].is_array();
    let desired_system = input[0].clone();
    let desired_tools = body["tools"].clone();
    let mut state = if old {
        prior.clone()
    } else {
        json!({"version":1,"root":root,"system":desired_system,"tools":desired_tools,"revisions":[]})
    };
    let mut effective = state["system"].clone();
    let mut active = inventory(&state["tools"]);
    body["tools"] = state["tools"].clone();
    let mut nodes = body["messages"].take();
    nodes[0] = effective.clone();
    let mut messages = Vec::new();
    let mut revisions = vec![];
    let mut hash = Digest::new(&SHA256);
    let mut anchor = String::new();
    for message in nodes.as_array_mut().unwrap().drain(..) {
        let bytes = serde_json::to_vec(&message).unwrap();
        hash.update(&(bytes.len() as u64).to_le_bytes());
        hash.update(&bytes);
        anchor = B64.encode(hash.clone().finish());
        messages.push(message);
        for revision in state["revisions"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["after"] == anchor)
        {
            if revision["system"].is_object() {
                effective = revision["system"].clone();
                messages.push(effective.clone());
            }
            if revision["declaration"]["tools"].is_array() {
                for key in revision["removed"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(V::as_str)
                {
                    active.remove(key);
                }
                active.extend(inventory(&revision["declaration"]["tools"]));
                messages.push(revision["declaration"].clone());
            }
            revisions.push(revision.clone());
        }
    }
    let wanted = inventory(&desired_tools);
    let removed: Vec<_> = active
        .keys()
        .filter(|k| !wanted.contains_key(*k))
        .cloned()
        .collect();
    let changes: Vec<_> = wanted
        .into_iter()
        .filter_map(|(name, t)| (active.get(&name) != Some(&t)).then_some(t))
        .collect();
    let mut revision = json!({"after":anchor});
    if effective != desired_system {
        messages.push(desired_system.clone());
        revision["system"] = desired_system;
    }
    if !removed.is_empty() || !changes.is_empty() {
        let mut declaration = json!({"role":"system","tools":changes});
        if !removed.is_empty() {
            declaration["content"] = json!(format!("Unavailable tools: {}.", removed.join(", ")));
            revision["removed"] = json!(removed);
        }
        messages.push(declaration.clone());
        revision["declaration"] = declaration;
    }
    if revision.as_object().unwrap().len() > 1 {
        revisions.push(revision);
    }
    state["revisions"] = V::Array(revisions);
    body["messages"] = V::Array(messages);
    state
}

// Revising the system message at every topic change can otherwise append
// multiple copies of the entire instructions after history was already sized.
fn replay_base<'a>(body: &V, prior: &'a V, bounded: bool) -> &'a V {
    if bounded
        && (prior["system"] != body["messages"][0]
            || prior["revisions"].as_array().is_some_and(|r| {
                r.iter().any(|v| v["system"].is_object())
                    || session::estimate(&prior["revisions"].to_string()) > 1024
            }))
    {
        &V::Null
    } else {
        prior
    }
}

#[test]
fn bounded_history_never_replays_obsolete_topic_instructions() {
    let mut body = json!({"tools":[],"messages":[{"role":"system","content":"A"},{"role":"user","content":"question"}]});
    let prior = encode(&mut body, &V::Null);
    assert_eq!(replay_base(&body, &prior, true), &prior);
    body["messages"][0]["content"] = json!("B");
    assert!(replay_base(&body, &prior, true).is_null());
    assert_eq!(replay_base(&body, &prior, false), &prior);
}

pub fn apply(task: &str, p: &V, body: &mut V) -> Result<()> {
    if p["toolSchemaPlacement"] != "message"
        || !safe(task)
        || body["messages"][0]["role"] != "system"
        || body["messages"][1].is_null()
        || !body["tools"].is_array()
    {
        return Ok(());
    }
    let key = fingerprint(&json!([p["id"], p["endpoint"], body["model"]])).replace('/', "_");
    let path = home().join("encoding").join(task).join(key);
    let prior = optional(&path, V::Null).unwrap_or_default();
    let state = encode(body, replay_base(body, &prior, p["boundedReplay"] == true));
    if state != prior {
        save(path, &state)?
    }
    Ok(())
}

#[test]
fn declarations_follow_the_history_and_reset_on_a_new_root() {
    let mut input = json!({"tools":[{"function":{"name":"read"}}],"messages":[{"role":"system","content":"original"},{"role":"user","content":"first"}]});
    let first = input.clone();
    let state = encode(&mut input, &V::Null);
    assert_eq!(input, first);
    let mut changed = first.clone();
    changed["messages"][0]["content"] = json!("new");
    changed["messages"]
        .as_array_mut()
        .unwrap()
        .push(json!({"role":"user","content":"second"}));
    changed["tools"] = json!([{"function":{"name":"find"}}]);
    let mut request = changed.clone();
    let state = encode(&mut request, &state);
    assert_eq!(request["tools"], first["tools"]);
    assert_eq!(
        &request["messages"].as_array().unwrap()[..2],
        first["messages"].as_array().unwrap()
    );
    assert_eq!(request["messages"][3]["content"], "new");
    assert_eq!(
        request["messages"][4]["content"],
        "Unavailable tools: read."
    );
    assert_eq!(request["messages"][4]["tools"], changed["tools"]);
    let mut next = changed.clone();
    next["messages"]
        .as_array_mut()
        .unwrap()
        .push(json!({"role":"user","content":"third"}));
    assert_eq!(encode(&mut next, &state), state);
    assert_eq!(
        &next["messages"].as_array().unwrap()[..5],
        request["messages"].as_array().unwrap()
    );
    changed["messages"][1]["content"] = json!("replaced");
    let new = changed.clone();
    assert_eq!(encode(&mut changed, &state)["revisions"], json!([]));
    assert_eq!(changed, new);
}
// Only reference a result that is still visible in this request. No disk
// cache, skipped execution or cross-task state. Keep the first copy intact.
pub fn project_results(messages: &[V]) -> std::borrow::Cow<'_, [V]> {
    use std::{borrow::Cow, collections::HashMap};
    let mut projected = Cow::Borrowed(messages);
    let mut seen = HashMap::new();
    for (i, m) in messages.iter().enumerate() {
        if m["role"] == "user" {
            seen.clear();
            continue;
        }
        if m["role"] != "tool" {
            continue;
        }
        if m["failed"] == true || m["truncated"] == true {
            continue;
        }
        let body = text(m, "content");
        let id = text(m, "tool_call_id");
        if body.len() < 512 || id.is_empty() || id.len() > 128 {
            continue;
        }
        let prior = *seen.entry(body).or_insert(id);
        if prior != id {
            projected.to_mut()[i]["content"] = json!(format!(
                "[Identical output to tool call {prior:?} above. Reuse that result.]"
            ));
        }
    }
    projected
}

#[test]
fn repeated_output_keeps_one_visible_copy_without_changing_history() {
    let result = |id: &str| json!({"role":"tool","tool_call_id":id,"content":"相同".repeat(500)});
    let mut history = vec![result("a"), result("b"), result("c")];
    history[2]["content"] = json!("不同".repeat(500));
    history.push(json!({"role":"user","content":"again"}));
    history.push(result("d"));
    let view = project_results(&history);
    assert_eq!(view.len(), history.len());
    assert_eq!(view[0], history[0]);
    assert_eq!(view[1]["tool_call_id"], "b");
    assert!(text(&view[1], "content").contains("\"a\""));
    assert_eq!(&view[2..], &history[2..]);
    assert_eq!(history[1], result("b"));
    assert_eq!(project_results(&history[1..])[0], history[1]);
}

// Preserve result status in storage and translate it at the request boundary.
// A command can produce plausible stdout and still exit unsuccessfully.
pub fn result_status(body: &mut V) {
    for message in body["messages"].as_array_mut().into_iter().flatten() {
        if message["role"] != "tool" {
            continue;
        }
        let Some(m) = message.as_object_mut() else {
            continue;
        };
        m.remove("originalChars");
        let failed = m.remove("failed") == Some(V::Bool(true));
        let cut = m.remove("truncated") == Some(V::Bool(true));
        let status = match (failed, cut) {
            (true, true) => "[Tool failed, output truncated]",
            (true, false) => "[Tool failed]",
            (false, true) => "[Tool output truncated]",
            _ => continue,
        };
        if let Some(V::String(output)) = m.get_mut("content") {
            output.insert_str(0, &format!("{status}\n"));
        }
    }
}

#[test]
fn status_survives_projection_without_extra_protocol_fields() {
    let original = json!({"role":"tool","tool_call_id":"1","failed":true,"truncated":true,"content":"partial"});
    let plain = json!({"role":"tool","tool_call_id":"2","content":"partial"});
    let mut body = json!({"messages":[original, plain]});
    result_status(&mut body);
    assert_eq!(
        body["messages"][0],
        json!({"role":"tool","tool_call_id":"1","content":"[Tool failed, output truncated]\npartial"})
    );
    assert_eq!(body["messages"][1], plain);
    assert_eq!(original["content"], "partial");
}
