use super::*;
use std::collections::BTreeMap;
pub fn client() -> Result<reqwest::Client> {
    static CLIENT: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    if let Some(client) = CLIENT.get() {
        return Ok(client.clone());
    }
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(15))
        // A long, active tool argument stream must finish before it can execute.
        .read_timeout(Duration::from_secs(600))
        .redirect(reqwest::redirect::Policy::none())
        .build()?;
    Ok(CLIENT.get_or_init(|| client).clone())
}
pub fn endpoint(p: &V, path: &str) -> Result<String> {
    let raw = text(p, "endpoint").trim_end_matches('/');
    let url = reqwest::Url::parse(raw)?;
    ensure!(
        matches!(url.scheme(), "http" | "https")
            && url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none(),
        "Invalid provider endpoint"
    );
    Ok(format!("{raw}/{path}"))
}
pub fn auth(req: reqwest::RequestBuilder, p: &V) -> reqwest::RequestBuilder {
    if text(p, "apiKey").is_empty() {
        req
    } else {
        req.bearer_auth(text(p, "apiKey"))
    }
}
#[derive(Default)]
struct Stream {
    answer: String,
    reasoning: String,
    calls: BTreeMap<u64, V>,
    end: bool,
    usage: V,
}
impl Stream {
    fn push(&mut self, v: &V, emit: &impl Fn(V) -> Result<()>) -> Result<()> {
        ensure!(v["error"].is_null(), "Model returned an error");
        if v["usage"].is_object() {
            self.usage = v["usage"].clone()
        }
        let c = &v["choices"][0];
        let d = if c["message"].is_object() {
            self.end = true;
            &c["message"]
        } else {
            &c["delta"]
        };
        if let Some(t) = d["content"].as_str() {
            self.answer.push_str(t);
            emit(json!({"type":"delta","text":t}))?
        }
        if let Some(t) = d["reasoning_content"].as_str() {
            if self.reasoning.is_empty() {
                emit(json!({"type":"reasoning"}))?
            }
            self.reasoning.push_str(t)
        }
        for (i, part) in d["tool_calls"].as_array().into_iter().flatten().enumerate() {
            if self.calls.is_empty() {
                emit(json!({"type":"preparing_tool","name":text(&part["function"],"name")}))?;
            }
            let idx = part["index"].as_u64().unwrap_or(i as u64);
            ensure!(idx < 128, "Too many tool calls");
            let call = self.calls.entry(idx).or_insert_with(
                || json!({"id":"","type":"function","function":{"name":"","arguments":""}}),
            );
            if !text(part, "id").is_empty() {
                call["id"] = part["id"].clone()
            }
            for key in ["name", "arguments"] {
                if let V::String(s) = &mut call["function"][key] {
                    s.push_str(text(&part["function"], key))
                }
            }
        }
        if let Some(reason) = c["finish_reason"].as_str() {
            ensure!(
                matches!(reason, "stop" | "tool_calls" | "end_turn"),
                "Model stopped before completing the response ({reason})"
            );
            self.end = true
        }
        Ok(())
    }
    fn finish(self) -> Result<V> {
        ensure!(self.end, "Model stream ended unexpectedly");
        ensure!(
            !self.answer.is_empty() || !self.calls.is_empty(),
            "Model returned no content"
        );
        let mut result = json!({"role":"assistant","content":self.answer});
        if !self.reasoning.is_empty() {
            result["reasoning_content"] = json!(self.reasoning)
        }
        if !self.calls.is_empty() {
            let mut ids = std::collections::HashSet::new();
            for c in self.calls.values() {
                ensure!(
                    !text(c, "id").is_empty()
                        && ids.insert(text(c, "id"))
                        && !text(&c["function"], "name").is_empty(),
                    "Incomplete tool call"
                );
                ensure!(
                    serde_json::from_str::<V>(text(&c["function"], "arguments"))
                        .is_ok_and(|v| v.is_object()),
                    "Incomplete tool arguments"
                )
            }
            result["tool_calls"] = V::Array(self.calls.into_values().collect())
        }
        Ok(result)
    }
}
pub fn configure(p: &mut V, model: &str, config: &V) {
    let selected = p["models"]
        .as_array()
        .and_then(|ms| ms.iter().find(|m| m["id"] == model))
        .cloned()
        .unwrap_or(V::Null);
    p["contextWindow"] = json!(
        selected["contextWindow"]
            .as_u64()
            .or(p["contextWindow"].as_u64())
            .or(config["contextWindow"].as_u64())
            .unwrap_or(32768)
    );
    p["maxTokens"] = json!(
        selected["maxOutputTokens"]
            .as_u64()
            .or(config["maxTokens"].as_u64())
    );
    p["toolSchemaPlacement"] = selected["toolSchemaPlacement"].clone();
    p["requestPriorityParameter"] = selected["requestPriorityParameter"].clone();
    p["temperature"] = config["temperature"].clone();
    p["reasoning"] = selected["reasoning"].clone();
    p["reasoningEffort"] = config["reasoningEffort"].clone();
}
fn options(p: &V, model: &str, body: &mut V) {
    let explicit = [model, text(p, "name"), text(p, "id"), text(p, "endpoint")]
        .iter()
        .any(|s| s.to_ascii_lowercase().contains("deepseek"));
    // Some deployments treat the final user entry as the entire request.
    // Coalesce plain text only on the wire. Preserve every journal entry and
    // never move a text fragment across an attachment, tool or assistant turn.
    if explicit && let Some(messages) = body.get_mut("messages").and_then(V::as_array_mut) {
        messages.dedup_by(|next, prior| {
            if next["role"] != "user" || prior["role"] != "user" {
                return false;
            }
            if let (V::String(first), Some(second)) =
                (&mut prior["content"], next["content"].as_str())
            {
                first.push('\n');
                first.push_str(second);
                return true;
            }
            false
        });
    }
    // The conversation API represents even a single user text part as a
    // content block. Keep attachments intact and leave persisted messages alone.
    if let Some(messages) = body.get_mut("messages").and_then(V::as_array_mut) {
        for m in messages
            .iter_mut()
            .filter(|m| m["role"] == "user" && m["content"].is_string())
        {
            let text = m["content"].take();
            m["content"] = json!([{"type":"text","text":text}]);
        }
    }
    // A deployment can imitate past shell calls. Keep the reminder scoped to
    // tool selection, separate from the user's text and the stored transcript.
    if explicit
        && let Some(rule) = p["turnGuidance"].as_str()
        && let Some(messages) = body.get_mut("messages").and_then(V::as_array_mut)
        && let Some(shell) = messages.iter().position(|m| {
            m["tool_calls"].as_array().is_some_and(|calls| {
                calls
                    .iter()
                    .any(|c| matches!(text(&c["function"], "name"), "bash" | "run"))
            })
        })
        && let Some((i, _)) = messages
            .iter()
            .enumerate()
            .skip(shell + 1)
            .find(|(_, m)| m["role"] == "user")
    {
        messages.insert(i, json!({"role":"system","content":rule}));
    }
    if p["requestPriorityParameter"] == "priority"
        && matches!(text(p, "api"), "" | "openai-completions")
    {
        body["priority"] = json!(if p["background"] == true {
            "background"
        } else {
            "foreground"
        });
    }
    if p["temperature"].is_number() {
        body["temperature"] = p["temperature"].clone();
    }
    if let Some(limit) = p["maxTokens"].as_u64().filter(|&x| x > 0) {
        body[if explicit {
            "max_tokens"
        } else {
            "max_completion_tokens"
        }] = json!(limit);
    }
    if let Some(enabled) = p["reasoning"].as_bool() {
        let on = enabled && p["reasoningEffort"] != "off";
        if explicit {
            body["thinking"] = json!({"type":if on {"enabled"}else{"disabled"}});
        }
        if on {
            body["reasoning_effort"] = json!(p["reasoningEffort"].as_str().unwrap_or("medium"));
        }
    }
}
pub async fn complete(
    task: Option<&str>,
    p: &V,
    model: &str,
    messages: &[V],
    tools: &V,
    emit: impl Fn(V) -> Result<()>,
) -> Result<V> {
    ensure!(
        matches!(text(p, "api"), "openai-completions" | "") && p["authMode"] != "subscription",
        "Choose a compatible chat provider"
    );
    let mut body = json!({"model":model,"stream":true,"messages":messages});
    options(p, model, &mut body);
    if !tools.as_array().is_none_or(Vec::is_empty) {
        body["tools"] = tools.clone()
    }
    if let Some(task) = task {
        encoding::apply(task, p, &mut body)?;
    }
    let start = std::time::Instant::now();
    let mut response = auth(client()?.post(endpoint(p, "chat/completions")?), p)
        .json(&body)
        .send()
        .await?;
    ensure!(
        response.status().is_success(),
        "Model request failed ({})",
        response.status()
    );
    let headers_ms = start.elapsed().as_millis();
    let mut stream = Stream::default();
    let mut buf = Vec::new();
    let json_body = response
        .headers()
        .get("content-type")
        .is_some_and(|s| s.as_bytes().starts_with(b"application/json"));
    let mut first_ms = None;
    let mut tool_ms = None;
    let mut longest_gap = 0;
    let mut last_chunk = start;
    if json_body {
        stream.push(&response.json().await?, &emit)?;
        first_ms = Some(start.elapsed().as_millis());
    } else {
        'chunks: while let Some(chunk) = response.chunk().await? {
            longest_gap = longest_gap.max(last_chunk.elapsed().as_millis());
            last_chunk = std::time::Instant::now();
            buf.extend_from_slice(&chunk);
            ensure!(buf.len() < 32_000_000, "Model response too large");
            while let Some(pos) = buf.iter().position(|b| *b == b'\n') {
                let line: Vec<_> = buf.drain(..=pos).collect();
                let line = std::str::from_utf8(&line)?.trim();
                let Some(data) = line.strip_prefix("data:") else {
                    continue;
                };
                let data = data.trim();
                if data == "[DONE]" {
                    break 'chunks;
                }
                if !data.is_empty() {
                    stream.push(&serde_json::from_str(data)?, &emit)?;
                    if tool_ms.is_none() && !stream.calls.is_empty() {
                        tool_ms = Some(start.elapsed().as_millis());
                    }
                    if first_ms.is_none()
                        && (!stream.answer.is_empty()
                            || !stream.reasoning.is_empty()
                            || !stream.calls.is_empty())
                    {
                        first_ms = Some(start.elapsed().as_millis());
                    }
                }
            }
        }
    }
    if let Some(tokens) = stream.usage["total_tokens"].as_u64() {
        let cached = stream.usage["prompt_cache_hit_tokens"]
            .as_u64()
            .or_else(|| stream.usage["prompt_tokens_details"]["cached_tokens"].as_u64());
        emit(
            json!({"type":"context","timing":{"headersMs":headers_ms,"firstOutputMs":first_ms,
                "firstToolMs":tool_ms,"durationMs":start.elapsed().as_millis(),"longestChunkGapMs":longest_gap,
                "completionTokens":stream.usage["completion_tokens"].as_u64(),
                "reasoningTokens":stream.usage["completion_tokens_details"]["reasoning_tokens"].as_u64(),
                "promptTokens":stream.usage["prompt_tokens"].as_u64(),"cachedTokens":cached},"context":{"usedTokens":tokens,"budgetTokens":p["contextWindow"],"state":"ready","exactTokens":true}}),
        )?
    }
    stream.finish()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fragmented_tool_arguments() -> Result<()> {
        let mut s = Stream::default();
        let emit = |_| Ok(());
        s.push(&json!({"choices":[{"delta":{"tool_calls":[{"index":0,"id":"a","function":{"name":"read","arguments":"{"}}]}}]}),&emit)?;
        s.push(&json!({"choices":[{"finish_reason":"tool_calls","delta":{"tool_calls":[{"index":0,"function":{"arguments":"}"}}]}}]}),&emit)?;
        assert_eq!(s.finish()?["tool_calls"][0]["function"]["arguments"], "{}");
        Ok(())
    }
    #[test]
    fn truncated_stream_does_not_execute() {
        let mut s = Stream::default();
        s.push(
            &json!({"choices":[{"delta":{"content":"partial"}}]}),
            &|_| Ok(()),
        )
        .unwrap();
        assert!(s.finish().is_err())
    }
}

#[test]
fn selected_model_limits_and_explicit_reasoning_are_respected() {
    let mut p = json!({"contextWindow":32768,"models":[{"id":"deepseek-test","contextWindow":524288,"maxOutputTokens":32768,"reasoning":true}]});
    let settings = json!({"maxTokens":4096,"temperature":1,"reasoningEffort":"high"});
    configure(&mut p, "deepseek-test", &settings);
    assert_eq!(p["contextWindow"], 524288);
    let mut body = json!({});
    options(&p, "deepseek-test", &mut body);
    assert_eq!(
        body,
        json!({"thinking":{"type":"enabled"},"reasoning_effort":"high","max_tokens":32768,"temperature":1})
    );
    configure(&mut p, "deepseek-test", &json!({"reasoningEffort":"off"}));
    let mut body = json!({});
    options(&p, "deepseek-test", &mut body);
    assert_eq!(body["thinking"]["type"], "disabled");
    assert!(body.get("reasoning_effort").is_none());
    configure(&mut p, "unknown", &settings);
    let mut body = json!({});
    options(&p, "unknown", &mut body);
    assert!(body.get("thinking").is_none() && body.get("reasoning_effort").is_none());
}

#[test]
fn adjacent_user_text_stays_together_without_crossing_message_boundaries() {
    let mut body = json!({"messages":[
        {"role":"user","content":"one"},{"role":"user","content":"two"},{"role":"user","content":"three"},
        {"role":"assistant","content":"answer"},{"role":"user","content":"four"},
        {"role":"user","content":[{"type":"text","text":"five"}]},{"role":"user","content":"six"}
    ]});
    options(&V::Null, "deepseek-test", &mut body);
    assert_eq!(body["messages"][0]["content"][0]["text"], "one\ntwo\nthree");
    assert_eq!(body["messages"].as_array().unwrap().len(), 5);
    assert_eq!(body["messages"][4]["content"][0]["text"], "six");
}

#[test]
fn priority_only_on_explicit_deployments() {
    let mut p = json!({"models":[{"id":"test","requestPriorityParameter":"priority"}]});
    configure(&mut p, "test", &json!({}));
    for (bg, expected) in [(false, "foreground"), (true, "background")] {
        p["background"] = json!(bg);
        let mut body = json!({});
        options(&p, "test", &mut body);
        assert_eq!(body["priority"], expected);
    }
    configure(&mut p, "other", &json!({}));
    let mut body = json!({});
    options(&p, "other", &mut body);
    assert!(body.get("priority").is_none());
}

#[test]
fn adjacent_followups_keep_tool_pairs_without_extra_instructions() {
    let prior = json!([{"role":"system","content":"base"},{"role":"user","content":"prior"},{"role":"assistant","tool_calls":[{"id":"1"}]},{"role":"tool","tool_call_id":"1","content":"result"},{"role":"user","content":"one"},{"role":"user","content":"two"}]);
    let mut wire = json!({"messages":prior});
    options(&json!({}), "deepseek-test", &mut wire);
    assert_eq!(wire["messages"][3], prior[3]);
    assert_eq!(wire["messages"].as_array().unwrap().len(), 5);
    assert_eq!(wire["messages"][4]["content"][0]["text"], "one\ntwo");
    assert_eq!(prior[4]["content"], "one");
}

#[test]
fn shell_guidance_keeps_its_position_across_followups() {
    let config = json!({"turnGuidance":"Use available web tools."});
    let mut input = json!({"messages":[{"role":"system","content":"base"},{"role":"user","content":"one"},{"role":"assistant","tool_calls":[{"id":"1","function":{"name":"bash"}}]},{"role":"tool","tool_call_id":"1","content":"ok"},{"role":"assistant","content":"done"},{"role":"user","content":"two"}]});
    let mut first = input.clone();
    options(&config, "deepseek-test", &mut first);
    assert_eq!(first["messages"][5]["role"], "system");
    input["messages"].as_array_mut().unwrap().extend([
        json!({"role":"assistant","content":"ok"}),
        json!({"role":"user","content":"three"}),
    ]);
    options(&config, "deepseek-test", &mut input);
    assert_eq!(
        &input["messages"].as_array().unwrap()[..7],
        first["messages"].as_array().unwrap()
    );
}
