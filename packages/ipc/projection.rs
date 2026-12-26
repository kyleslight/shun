use super::*;
pub fn project(turns: &mut Vec<V>, env: &V) {
    let p = &env["payload"];
    let at = &env["at"];
    let run = &p["runId"];
    if p["type"] == "report" {
        turns.push(json!({"id":run,"role":"assistant","content":p["text"],"backgroundUpdate":p["backgroundUpdate"],"startedAt":at,"completedAt":at}));
        return;
    }
    if p["type"] == "request" {
        turns.push(json!({"id":p["messageId"],"role":"user","content":p["text"],"attachments":p["attachments"],"startedAt":at}));
        if p["delivery"].is_null() {
            turns.push(json!({"id":run,"role":"assistant","content":"","tools":[],"timeline":[],"startedAt":at}))
        }
        return;
    }
    let Some(t) = turns
        .iter_mut()
        .rev()
        .find(|t| t["id"] == *run && t["role"] == "assistant")
    else {
        return;
    };
    let e = &p["event"];
    t["lastActivityAt"] = at.clone();
    match text(e, "type") {
        "request_sent" => t["requestSent"] = json!(true),
        "phase" => {
            t["waitingForModel"] = json!(true);
            t["phase"] = e["text"].clone();
        }
        "preparing_tool" | "reasoning" => {
            if e["type"] == "preparing_tool" && t["tools"].as_array().is_some_and(Vec::is_empty) {
                t["openingReady"] = json!(true);
            }
            t["waitingForModel"] = json!(true);
            t["phase"] = json!(match text(e, "name") {
                "write" | "edit" => "Generating changes",
                "browser_debug" | "browser_preview_act" => "Preparing preview",
                _ => "Thinking",
            });
        }
        "delta" | "error" => {
            t["phase"] = V::Null;
            t["waitingForModel"] = json!(false);
            let delta = text(e, "text");
            if let V::String(s) = &mut t["content"] {
                s.push_str(delta)
            }
            if let Some(tl) = t["timeline"].as_array_mut() {
                if let Some(last) = tl.last_mut().filter(|v| v["type"] == "text") {
                    if let V::String(s) = &mut last["text"] {
                        s.push_str(delta)
                    }
                } else {
                    tl.push(json!({"type":"text","text":delta}))
                }
            }
            if e["type"] == "error" {
                t["error"] = json!(true);
                t["completedAt"] = at.clone()
            }
        }
        "tool" => {
            t["phase"] = V::Null;
            t["waitingForModel"] = json!(false);
            let tool = &e["tool"];
            for k in ["tools", "timeline"] {
                if let Some(a) = t[k].as_array_mut() {
                    let entry = if k == "tools" {
                        tool.clone()
                    } else {
                        e.clone()
                    };
                    if let Some(prev) = a
                        .iter_mut()
                        .find(|x| x["id"] == tool["id"] || x["tool"]["id"] == tool["id"])
                    {
                        *prev = entry
                    } else {
                        a.push(entry)
                    }
                }
            }
        }
        "context" => t["contextUsage"] = e["context"].clone(),
        "done" | "cancelled" => t["completedAt"] = at.clone(),
        _ => {}
    }
}
