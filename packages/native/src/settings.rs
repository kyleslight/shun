use super::*;
pub fn skills(config: &V) -> Vec<V> {
    let mut rows = vec![];
    let dir = root().join("skills");
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path().join("SKILL.md");
        if let Ok(body) = fs::read_to_string(&path) {
            let name = entry.file_name().to_string_lossy().to_string();
            let enabled = !config["skills"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|s| s["id"] == name && s["enabled"] == false);
            let description = body
                .lines()
                .find_map(|l| l.strip_prefix("description:"))
                .unwrap_or("")
                .trim();
            rows.push(json!({"id":name,"name":name,"path":path,"origin":"local","description":description,"enabled":enabled}))
        }
    }
    for (manifest, dir) in plugins::packages().unwrap_or_default() {
        if manifest["installed"] != true { continue; }
        let owner = text(&manifest, "id");
        for contribution in manifest["contributes"]["skills"].as_array().into_iter().flatten() {
            let Ok(folder) = plugins::inside(&dir, text(contribution,"path")) else { continue };
            for entry in fs::read_dir(&folder).into_iter().flatten().flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if !safe(&name) { continue; }
                let Ok(path) = plugins::inside(&folder, &format!("{name}/SKILL.md")) else { continue };
                let Ok(body) = fs::read_to_string(&path) else { continue };
                let id = format!("{owner}:{name}");
                let description = body.lines().find_map(|l| l.strip_prefix("description:")).unwrap_or("").trim();
                let enabled = manifest["enabled"] == true && manifest["skillSettings"][&id] != false
                    && manifest["skillSettings"][&name] != false
                    && !config["skills"].as_array().into_iter().flatten().any(|s| s["id"]==id && s["enabled"]==false);
                rows.push(json!({"id":id,"name":name,"path":path,"origin":"plugin","pluginId":owner,"description":description,"enabled":enabled}));
            }
        }
    }
    rows.sort_by(|a,b| text(a,"id").cmp(text(b,"id")));
    rows
}
fn public(c: &V) -> V {
    let mut ps = c["providers"].clone();
    for p in ps.as_array_mut().into_iter().flatten() {
        p["hasKey"] = json!(!text(p, "apiKey").is_empty());
        if let Some(obj) = p.as_object_mut() {
            obj.remove("apiKey");
        }
    }
    json!({"providers":ps,"model":c["model"],"providerId":c["providerId"],"contextWindow":c["contextWindow"],"maxTokens":c["maxTokens"]})
}
fn prefs(c: &V) -> V {
    let mut out = json!({"theme":"system","language":"system","accent":"blue","sendWhileRunning":"interrupt","temperature":0.5,"reasoningEffort":"medium","executionStrategy":"balanced"});
    for (k, v) in out.as_object_mut().unwrap() {
        if !c[k].is_null() {
            *v = c[k].clone()
        }
    }
    out
}
pub async fn probe(db: Shared, method: &str, i: V) -> Result<V> {
    let p = db.lock().unwrap().config["providers"]
        .as_array()
        .context("No providers")?
        .iter()
        .find(|p| p["id"] == i["id"])
        .context("Unknown provider")?
        .clone();
    if p["authMode"] == "subscription" && method == "provider.models" {
        return refresh_subscription(db, &p["id"]).await;
    }
    let start = now();
    let client = provider::client()?;
    if method == "provider.test" {
        let ok=provider::auth(client.post(provider::endpoint(&p,"chat/completions")?).timeout(Duration::from_secs(600)),&p).json(&json!({"model":i["model"],"messages":[{"role":"user","content":"Hello"}],"max_tokens":1})).send().await?.status().is_success();
        return Ok(json!({"ok":ok,"latencyMs":now()-start}));
    }
    let v: V = provider::auth(client.get(provider::endpoint(&p, "models")?).timeout(Duration::from_secs(600)), &p)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let models = v["data"]
        .as_array()
        .or_else(|| v.as_array())
        .context("Invalid model list")?;
    deployment::refresh(&db, true).await;
    let mut state = db.lock().unwrap();
    let mut config = state.config.clone();
    let connection = config["providers"].as_array_mut()
        .and_then(|ps| ps.iter_mut().find(|row| row["id"] == p["id"] && row["endpoint"] == p["endpoint"]))
        .context("Connection changed")?;
    for m in models {
        if let Some(id) = m.as_str().or_else(|| m["id"].as_str()).filter(|id| !id.is_empty()) {
            deployment::register(connection, id, m);
        }
    }
    deployment::sync(&mut config);
    save(home().join("settings.json"), &config)?;
    state.config = config;
    Ok(V::Array(
        models
            .iter()
            .filter_map(|m| m.as_str().or_else(|| m["id"].as_str()))
            .filter(|s| !s.is_empty())
            .map(|s| json!(s))
            .collect(),
    ))
}
pub fn request(s: &mut State, m: &str, i: &mut V) -> Result<V> {
    match m {
        "configuration" => return Ok(public(&s.config)),
        "preferences.read" => return Ok(prefs(&s.config)),
        "skill.list" => return Ok(V::Array(skills(&s.config))),
        "assistant.overview" => {
            let limit = i["limit"].as_u64().unwrap_or(25).clamp(1, 100) as usize;
            let r = i["runsOffset"].as_u64().unwrap_or_default() as usize;
            let a = i["memoriesOffset"].as_u64().unwrap_or_default() as usize;
            let mut tasks: Vec<_> = s
                .tasks
                .values()
                .filter(|t| t["parentTaskId"] == "shun-personal-assistant")
                .cloned()
                .collect();
            tasks.sort_by_key(|t| std::cmp::Reverse(t["updatedAt"].as_u64()));
            let memories: Vec<_> = s
                .memories
                .as_array()
                .into_iter()
                .flatten()
                .filter(|m| !recall::monitor(text(m, "scope")))
                .collect();
            let runs = tasks
                .iter_mut()
                .skip(r)
                .take(limit)
                .map(|t| {
                    t["background"] = json!(true);
                    t["status"] = json!(if s.active.contains_key(text(t, "id")) {
                        "running"
                    } else {
                        "completed"
                    });
                    t.clone()
                })
                .collect::<Vec<_>>();
            let schedules: Vec<_> = s.schedules["schedules"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|x| x["taskId"] == "shun-personal-assistant")
                .collect();
            return Ok(
                json!({"vaultRequest":vault::pending(),"vaultStatus":vault::status(),"schedules":schedules,"runs":runs,"memories":memories.iter().skip(a).take(limit).collect::<Vec<_>>(),"nextRunsOffset":(tasks.len()>r+limit).then_some(r+limit),"nextMemoriesOffset":(memories.len()>a+limit).then_some(a+limit)}),
            );
        }
        "assistant.memory.update" => {
            let mut all = s.memories.clone();
            let rows = all.as_array_mut().context("Invalid memories")?;
            let idx = rows
                .iter()
                .position(|m| m["id"] == i["id"])
                .context("Unknown memory")?;
            if i["remove"] == true {
                rows.remove(idx);
            } else {
                ensure!(!text(i, "text").trim().is_empty(), "Enter memory");
                rows[idx]["text"] = i["text"].clone();
                rows[idx]["updatedAt"] = json!(now())
            }
            save(home().join("memory.json"), &all)?;
            s.memories = all;
            return Ok(json!(true));
        }
        "schedule.list" => return Ok(s.schedules["schedules"].clone()),
        "model.select" if i["taskId"].is_string() => return s.change(text(i, "taskId"), m, i),
        _ => {}
    }
    let mut c = s.config.clone();
    match m {
        "preferences.set" => {
            let k = text(i, "key");
            ensure!(
                !prefs(&c)[k].is_null()
                    && (if k == "temperature" {
                        i["value"]
                            .as_f64()
                            .is_some_and(|v| (0.0..=2.0).contains(&v))
                    } else {
                        i["value"].is_string()
                    }),
                "Invalid setting"
            );
            c[k] = i["value"].clone()
        }
        "provider.save" | "preferences.connection" => {
            provider::endpoint(i, "models")?;
            let ps = c["providers"].as_array_mut().context("No providers")?;
            if let Some(p) = ps.iter_mut().find(|p| p["id"] == i["id"]) {
                if let Some(limit) = i["contextWindow"]
                    .as_u64()
                    .filter(|v| (1024..=10_000_000).contains(v))
                {
                    p["contextWindow"] = json!(limit)
                }
                for k in ["name", "endpoint", "apiKey", "api"] {
                    if i[k].is_string() {
                        p[k] = i[k].clone()
                    }
                }
            } else {
                let id = uid();
                ps.push(json!({"id":id,"name":i["name"],"endpoint":i["endpoint"],"api":i["api"].as_str().unwrap_or("openai-completions"),"apiKey":i["apiKey"],"models":[],"contextWindow":32768,"kind":"custom"}));
                if ps.len() == 1 {
                    c["providerId"] = json!(id)
                }
            }
        }
        "preferences.deployment" => {
            let ctx = i["contextWindow"].as_u64().unwrap_or_default();
            ensure!(
                (1024..=10000000).contains(&ctx)
                    && (1..=ctx).contains(&i["maxOutputTokens"].as_u64().unwrap_or(0)),
                "Invalid model limits"
            );
            let model = c["providers"]
                .as_array_mut()
                .context("No providers")?
                .iter_mut()
                .find(|p| p["id"] == i["providerId"])
                .and_then(|p| p["models"].as_array_mut())
                .and_then(|ms| ms.iter_mut().find(|m| m["id"] == i["id"]))
                .context("Unknown deployment")?;
            model["automaticLimits"] = json!(false);
            model["contextWindow"] = i["contextWindow"].clone();
            model["maxOutputTokens"] = i["maxOutputTokens"].clone();
            if c["providerId"] == i["providerId"] && c["model"] == i["id"] {
                c["contextWindow"] = i["contextWindow"].clone();
                c["maxTokens"] = i["maxOutputTokens"].clone()
            }
        }
        "provider.remove" => {
            ensure!(c["providerId"] != i["id"], "Choose another provider first");
            c["providers"]
                .as_array_mut()
                .context("No providers")?
                .retain(|p| p["id"] != i["id"])
        }
        "model.select" => {
            ensure!(
                !text(i, "model").is_empty()
                    && c["providers"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .any(|p| p["id"] == i["providerId"]),
                "Choose a provider and model"
            );
            c["providerId"] = i["providerId"].clone();
            c["model"] = i["model"].clone();
            deployment::sync(&mut c)
        }
        "skill.toggle" => {
            if !c["skills"].is_array() {
                c["skills"] = json!([])
            }
            let rows = c["skills"].as_array_mut().unwrap();
            rows.retain(|v| v["id"] != i["id"]);
            rows.push(i.clone())
        }
        _ => bail!("Unavailable operation: {m}"),
    }
    save(home().join("settings.json"), &c)?;
    s.config = c;
    Ok(if m.starts_with("preferences.") {
        prefs(&s.config)
    } else {
        public(&s.config)
    })
}

fn subscription_catalog(mut rows: Vec<V>) -> Result<V> {
    rows.sort_by_key(|r| r["priority"].as_u64().unwrap_or(999));
    let mut seen = std::collections::HashSet::new();
    let mut models = vec![];
    for r in rows {
        let id = text(&r, "slug");
        let window = r["context_window"].as_u64().unwrap_or_default();
        if r["visibility"] != "list"
            || r["supported_in_api"] == false
            || window == 0
            || id.is_empty()
            || !seen.insert(id.to_owned())
        {
            continue;
        }
        let max = r["max_output_tokens"]
            .as_u64()
            .filter(|n| *n > 0)
            .unwrap_or(128000)
            .min(window);
        models.push(
            json!({"id":id,"name":r["display_name"].as_str().unwrap_or(id),
            "contextWindow":window,"maxOutputTokens":max,
            "reasoning":r["supported_reasoning_levels"].as_array().is_some_and(|v|!v.is_empty()),
            "vision":r["input_modalities"].as_array().is_some_and(|v|v.iter().any(|m|m=="image"))}),
        );
    }
    ensure!(!models.is_empty(), "No subscription models returned");
    Ok(V::Array(models))
}

async fn refresh_subscription(db: Shared, id: &V) -> Result<V> {
    static LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _guard = LOCK.lock().await;
    ensure!(
        id == "chatgpt-subscription"
            && env::var_os("SHUN_HOME").is_none()
            && env::var_os("SHUN_USER_DATA").is_none(),
        "Subscription profile unavailable"
    );
    let helper = env::current_exe()?.with_file_name("ShunPairing");
    let out = tokio::time::timeout(
        Duration::from_secs(60),
        tokio::process::Command::new(helper)
            .arg("--subscription-models")
            .kill_on_drop(true)
            .output(),
    )
    .await??;
    if !out.status.success() {
        return Ok(json!({"failure":if out.status.code()==Some(3){"signin"}else{"refresh"}}));
    }
    let models = subscription_catalog(serde_json::from_slice(&out.stdout)?)?;
    let mut state = db.lock().unwrap();
    let mut config = state.config.clone();
    let connection = config["providers"]
        .as_array_mut()
        .context("Missing connections")?
        .iter_mut()
        .find(|p| p["id"] == *id && p["authMode"] == "subscription")
        .context("Subscription removed")?;
    connection["models"] = models.clone();
    connection["contextWindow"] = models[0]["contextWindow"].clone();
    save(home().join("settings.json"), &config)?;
    state.config = config;
    Ok(models)
}

#[test]
fn subscription_refresh_respects_visibility_order_and_limits() {
    let entry = json!({"slug":"new","visibility":"list","context_window":8000,"priority":1,"input_modalities":["image"]});
    let list = subscription_catalog(vec![
        json!({"slug":"old","visibility":"list","context_window":32000}),
        entry.clone(),
        entry,
        json!({"slug":"secret","visibility":"hide","context_window":1}),
        json!({"slug":"disabled","visibility":"list","context_window":1,"supported_in_api":false}),
    ])
    .unwrap();
    assert_eq!(list.as_array().unwrap().len(), 2);
    assert_eq!(list[0]["id"], "new");
    assert_eq!(list[0]["maxOutputTokens"], 8000);
    assert_eq!(list[0]["vision"], true);
    assert!(subscription_catalog(vec![]).is_err());
}
