use super::*;
use std::sync::{LazyLock, RwLock};

// Only download the public index. Local addresses, IDs and credentials stay local.
static INDEX: LazyLock<RwLock<V>> =
    LazyLock::new(|| RwLock::new(read(home().join("model-limits.json")).unwrap_or_default()));

fn base(url: &str) -> &str {
    let url = url.trim_end_matches('/');
    url.strip_suffix("/v1").unwrap_or(url)
}

fn index(data: &V) -> V {
    let mut limits = json!({});
    for provider in data.as_object().into_iter().flat_map(|o| o.values()) {
        let endpoint = base(text(provider, "api"));
        if !endpoint.starts_with("https://") {
            continue;
        }
        for (key, m) in provider["models"].as_object().into_iter().flatten() {
            let id = m["id"].as_str().unwrap_or(key);
            if let (Some(ctx), Some(out)) = (
                m["limit"]["context"].as_u64(),
                m["limit"]["output"].as_u64(),
            ) && (1024..=10_000_000).contains(&ctx)
                && out > 0
            {
                limits[endpoint][id] = json!([ctx, out.min(ctx)]);
            }
        }
    }
    limits
}

async fn download() -> Result<V> {
    let mut response = provider::client()?
        .get("https://models.dev/api.json")
        .timeout(Duration::from_secs(6))
        .send()
        .await?
        .error_for_status()?;
    let mut data = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        ensure!(
            data.len() + chunk.len() <= 32_000_000,
            "Model list too large"
        );
        data.extend_from_slice(&chunk);
    }
    let limits = index(&serde_json::from_slice(&data)?);
    ensure!(
        limits.as_object().is_some_and(|v| !v.is_empty()),
        "Invalid model list"
    );
    Ok(json!({"updatedAt":now(),"limits":limits}))
}

pub(super) async fn refresh(db: &Shared, force: bool) {
    static LAST: tokio::sync::Mutex<u64> = tokio::sync::Mutex::const_new(0);
    if !db.lock().unwrap().config["providers"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|p| p["authMode"] != "subscription" && text(p, "endpoint").starts_with("https://"))
    {
        return;
    }
    let mut last = LAST.lock().await;
    let updated = INDEX.read().unwrap()["updatedAt"].as_u64().unwrap_or(0);
    if !force
        && (now().saturating_sub(updated) < 24 * 3600_000 || now().saturating_sub(*last) < 300_000)
    {
        return;
    }
    *last = now();
    if let Ok(catalog) = download().await {
        let _ = save(home().join("model-limits.json"), &catalog);
        *INDEX.write().unwrap() = catalog;
        let mut state = db.lock().unwrap();
        restore(&mut state.config);
    }
}

fn defaults(endpoint: &str, id: &str) -> Option<(u64, u64)> {
    let index = INDEX.read().unwrap();
    let entry = &index["limits"][base(endpoint)][id];
    Some((entry[0].as_u64()?, entry[1].as_u64()?))
}

pub(super) fn register(p: &mut V, id: &str, metadata: &V) -> (u64, u64) {
    let preset = defaults(text(p, "endpoint"), id);
    let fallback = p["contextWindow"].as_u64().unwrap_or(32768);
    if !p["models"].is_array() {
        p["models"] = json!([]);
    }
    let models = p["models"].as_array_mut().unwrap();
    let index = models
        .iter()
        .position(|m| m["id"] == id || m == id)
        .unwrap_or_else(|| {
            models.push(json!({"id":id,"automaticLimits":true}));
            models.len() - 1
        });
    let model = &mut models[index];
    if model.is_string() {
        *model = json!({"id":id,"automaticLimits":true});
    }
    let number = |keys: &[&str]| {
        keys.iter()
            .find_map(|k| metadata[*k].as_u64().filter(|v| *v > 0))
    };
    let remote_ctx = number(&[
        "contextWindow",
        "context_window",
        "context_length",
        "max_model_len",
    ])
    .filter(|n| (1024..=10_000_000).contains(n));
    let remote_out = number(&[
        "maxOutputTokens",
        "max_output_tokens",
        "max_completion_tokens",
    ]);
    if model["automaticLimits"] == true {
        if let Some(n) = remote_ctx {
            model["reportedContext"] = json!(n)
        }
        if let Some(n) = remote_out {
            model["reportedOutput"] = json!(n)
        }
    }
    let resolve =
        |key: &str, reported: &str, remote: Option<u64>, catalog: Option<u64>, fallback: u64| {
            let saved = model[key].as_u64();
            if model["automaticLimits"] == true {
                model[reported].as_u64().or(catalog).or(saved)
            } else {
                saved.or(remote).or(catalog)
            }
            .unwrap_or(fallback)
        };
    let ctx = resolve(
        "contextWindow",
        "reportedContext",
        remote_ctx,
        preset.map(|v| v.0),
        fallback,
    );
    let out = resolve(
        "maxOutputTokens",
        "reportedOutput",
        remote_out,
        preset.map(|v| v.1),
        8192,
    )
    .min(ctx);
    model["contextWindow"] = json!(ctx);
    model["maxOutputTokens"] = json!(out);
    (ctx, out)
}

pub(super) fn restore(c: &mut V) {
    let provider = c["providerId"].clone();
    let current = text(c, "model").to_owned();
    let legacy = c["contextWindow"] == 32768 && c["maxTokens"] == 8192;
    let mut update = false;
    for p in c["providers"].as_array_mut().into_iter().flatten() {
        if p["authMode"] == "subscription" {
            continue;
        }
        let ids: Vec<_> = p["models"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|m| m["automaticLimits"] == true)
            .map(|m| text(m, "id").to_owned())
            .collect();
        for id in ids {
            register(p, &id, &V::Null);
            update |= p["id"] == provider && current == id;
        }
        update |=
            p["id"] == provider && defaults(text(p, "endpoint"), &current).is_some() && legacy;
    }
    if update {
        sync(c)
    }
}

pub(super) fn sync(c: &mut V) {
    let provider = c["providerId"].clone();
    let id = text(c, "model").to_owned();
    if id.is_empty() {
        return;
    }
    let Some(p) = c["providers"]
        .as_array_mut()
        .and_then(|ps| ps.iter_mut().find(|p| p["id"] == provider))
    else {
        return;
    };
    if p["authMode"] == "subscription" {
        return;
    }
    let (ctx, out) = register(p, &id, &V::Null);
    c["contextWindow"] = json!(ctx);
    c["maxTokens"] = json!(out);
}

#[test]
fn new_models_use_live_limits_and_keep_manual_edits() {
    let data = json!({"cloud":{"api":"https://example.invalid","models":{"next":{"limit":{"context":987654,"output":45678}}}}});
    let limits = index(&data);
    assert_eq!(
        limits[base("https://example.invalid/v1/")]["next"],
        json!([987654, 45678])
    );
    assert!(limits["https://proxy.invalid"].is_null());
    let mut p = json!({"endpoint":"https://proxy.invalid"});
    register(&mut p, "next", &V::Null);
    assert_eq!(
        register(
            &mut p,
            "next",
            &json!({"max_model_len":65536,"max_output_tokens":4096})
        ),
        (65536, 4096)
    );
    p["models"][0]["automaticLimits"] = json!(false);
    p["models"][0]["maxOutputTokens"] = json!(2020);
    assert_eq!(
        register(&mut p, "next", &json!({"max_output_tokens":8888})),
        (65536, 2020)
    );
}
