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
    let state = encode(body, &prior);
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
