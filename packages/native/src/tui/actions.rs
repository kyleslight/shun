use super::*;
impl Ui {
    pub(super) async fn session(&mut self, scoped: bool) -> Result<String> {
        let all = call("task.list", json!({})).await?;
        let mut list = rows(&all)
            .filter(|t| t["purpose"] != "background" && !t["archivedAt"].is_number())
            .collect::<Vec<_>>();
        list.sort_by_key(|t| {
            std::cmp::Reverse((
                t["lastActivityAt"]
                    .as_u64()
                    .or_else(|| t["updatedAt"].as_u64()),
                t["createdAt"].as_u64(),
            ))
        });
        let choices = |local: bool| {
            list.iter()
                .filter(|t| !local || t["workspace"] == self.view["task"]["workspace"])
                .map(|t| {
                    let name = format!(
                        "{}{}",
                        if t["activeRun"].is_string() {
                            "● "
                        } else {
                            ""
                        },
                        text(t, "title")
                    );
                    item(text(t, "id"), &name, text(t, "workspace"))
                })
                .collect::<Vec<_>>()
        };
        let all = choices(false);
        if !scoped {
            return self.choose("Tasks", all);
        }
        let mut here = choices(true);
        let other = here.len() < all.len();
        here.push(item("__new__", "New conversation", ""));
        if other {
            here.push(item("__all__", "Show all workspaces…", ""))
        }
        let chosen = self.choose("Resume conversation · current workspace", here)?;
        match chosen.as_str() {
            "__all__" => self.choose("Resume conversation · all workspaces", all),
            "__new__" => self.create("").await,
            _ => Ok(chosen),
        }
    }
    pub(super) async fn create(&self, path: &str) -> Result<String> {
        let ws = match path {
            "" => self.view["task"]["workspace"].clone(),
            "--no-workspace" => json!(""),
            _ => json!(self.path(path).canonicalize()?),
        };
        Ok(text(&call("task.create", json!({"workspace":ws})).await?, "id").into())
    }
    pub(super) fn path(&self, s: &str) -> PathBuf {
        let path = s.trim().trim_matches(['\'', '"']).replace("\\ ", " ");
        if let Some(rest) = path.strip_prefix("~/") {
            return env::home_dir().unwrap_or_default().join(rest);
        }
        Path::new(text(&self.view["task"], "workspace")).join(path)
    }
    async fn provider(&mut self, existing: Option<&V>) -> Result<String> {
        let mut catalog: Vec<V> =
            serde_json::from_str(include_str!("../../../desktop/services/src/catalog.json"))?;
        for (name, url) in [
            ("Ollama", "http://localhost:11434/v1"),
            ("LM Studio", "http://localhost:1234/v1"),
        ] {
            catalog.push(
                json!({"name":name,"endpoint":url,"group":"local","api":"openai-completions"}),
            )
        }
        let catalog = V::Array(catalog);
        let mut p = if let Some(old) = existing {
            old.clone()
        } else {
            let mut items = rows(&catalog)
                .map(|p| item(text(p, "name"), text(p, "name"), text(p, "group")))
                .collect::<Vec<_>>();
            items.push(item(
                "custom",
                "Custom provider…",
                "Use your own API base URL",
            ));
            let key = self.choose("Connect a provider · type to search", items)?;
            rows(&catalog)
                .find(|p| p["name"] == key)
                .cloned()
                .unwrap_or(json!({}))
        };
        if existing.is_some() || p["name"].is_null() {
            p["name"] = json!(self.ask("Provider name", text(&p, "name"), false)?);
            p["api"] = json!(self.choose(
                "API format",
                options(&[
                    "openai-completions",
                    "openai-responses",
                    "anthropic-messages",
                    "google-generative-ai"
                ])
            )?);
        }
        ensure!(!text(&p, "name").trim().is_empty(), "Enter a name");
        if existing.is_some() || text(&p, "endpoint").is_empty() || p["group"] == "local" {
            p["endpoint"] = json!(self.ask("API base URL", text(&p, "endpoint"), false)?)
        }
        let key=self.ask("API key · Paste your key · Esc to cancel\nLeave blank for a local service or to keep the current key.","",true)?;
        if !key.is_empty() || existing.is_none() {
            p["apiKey"] = json!(key)
        }
        if existing.is_some() {
            let size = self
                .ask(
                    "Context window (tokens)",
                    &p["contextWindow"].as_u64().unwrap_or(32768).to_string(),
                    false,
                )?
                .parse::<u64>()?;
            ensure!((1024..=10000000).contains(&size), "Invalid context window");
            p["contextWindow"] = json!(size)
        }
        let saved = call("provider.save", p).await?;
        Ok(if let Some(old) = existing {
            text(old, "id").into()
        } else {
            text(
                rows(&saved["providers"])
                    .next_back()
                    .context("No provider")?,
                "id",
            )
            .into()
        })
    }
    async fn configure_model(&mut self, pid: Option<String>) -> Result<()> {
        let config = call("configuration", json!({})).await?;
        let list = rows(&config["providers"])
            .map(|p| item(text(p, "id"), text(p, "name"), text(p, "endpoint")))
            .collect::<Vec<_>>();
        let id = match pid {
            Some(i) => i,
            None if list.is_empty() => self.provider(None).await?,
            None if list.len() == 1 => list[0].0.clone(),
            None => self.choose("Choose provider", list)?,
        };
        self.toast("Loading models…");
        self.draw(&Editor::default(), Some(&[]), false, &[])?;
        let mut models = rows(&config["providers"])
            .find(|p| p["id"] == id)
            .map(|p| p["models"].clone())
            .unwrap_or_default();
        if let Ok(Ok(found)) = tokio::time::timeout(
            Duration::from_secs(8),
            call("provider.models", json!({"id":id})),
        )
        .await
            && rows(&found).next().is_some()
        {
            models = found
        }
        self.until = 0;
        let mut choices = rows(&models)
            .map(|m| m.as_str().unwrap_or_else(|| text(m, "id")))
            .filter(|s| !s.is_empty())
            .map(|s| item(s, s, ""))
            .collect::<Vec<_>>();
        choices.push(item("", "Enter a model ID…", ""));
        let mut model = self.choose("Choose model", choices)?;
        if model.is_empty() {
            model = self.ask("Model ID", "", false)?
        }
        self.select_model(&id, &model).await
    }
    async fn select_model(&mut self, pid: &str, m: &str) -> Result<()> {
        ensure!(!m.trim().is_empty(), "Choose a model");
        call("model.select", json!({"providerId":pid,"model":m})).await?;
        if !self.id.is_empty() {
            call(
                "model.select",
                json!({"taskId":self.id,"providerId":pid,"model":m}),
            )
            .await?;
            self.view["task"]["model"] = json!(m);
            self.view["task"]["providerId"] = json!(pid)
        }
        Ok(())
    }
    async fn providers(&mut self) -> Result<()> {
        let config = call("configuration", json!({})).await?;
        let mut choices = rows(&config["providers"])
            .map(|p| item(text(p, "id"), text(p, "name"), text(p, "endpoint")))
            .collect::<Vec<_>>();
        choices.push(item("", "Add provider…", ""));
        let id = self.choose("Providers", choices)?;
        if id.is_empty() {
            let pid = self.provider(None).await?;
            return self.configure_model(Some(pid)).await;
        }
        let p = rows(&config["providers"])
            .find(|p| p["id"] == id)
            .context("Unknown provider")?;
        match self
            .choose(
                text(p, "name"),
                options(&[
                    "Select model",
                    "Update API key",
                    "Advanced settings",
                    "Test model",
                    "Clear API key",
                    "Remove",
                ]),
            )?
            .as_str()
        {
            "Select model" => self.configure_model(Some(id)).await?,
            "Advanced settings" => {
                self.provider(Some(p)).await?;
                self.toast("Provider saved.")
            }
            "Test model" => {
                let m = self.ask(
                    "Model ID",
                    &text(&self.view["task"], "model").to_owned(),
                    false,
                )?;
                let r = call("provider.test", json!({"id":id,"model":m})).await?;
                self.toast(&format!(
                    "{} · {}ms",
                    if r["ok"] == true {
                        "Connected"
                    } else {
                        "Failed"
                    },
                    r["latencyMs"]
                ))
            }
            "Remove" => {
                if self.choose("Remove provider?", options(&["Keep", "Remove"]))? == "Remove" {
                    call("provider.remove", json!({"id":id})).await?;
                }
            }
            action => {
                let mut next = p.clone();
                let key = if action == "Clear API key" {
                    String::new()
                } else {
                    let s = self.ask("API key — leave blank to keep existing key", "", true)?;
                    if s.is_empty() {
                        return Ok(());
                    }
                    s
                };
                next["apiKey"] = json!(key);
                call("provider.save", next).await?;
                self.toast("API key updated.")
            }
        }
        Ok(())
    }
    pub(super) async fn setup(&mut self) -> Result<()> {
        let config = call("configuration", json!({})).await?;
        if text(&config, "model").is_empty() || rows(&config["providers"]).next().is_none() {
            self.configure_model(None).await?
        }
        Ok(())
    }
    async fn trust(&mut self) -> Result<()> {
        let answer=self.choose("Load project-local settings and extensions? This is separate from file and shell access.",options(&["Do not trust project configuration","Trust this project"]))?;
        call(
            "task.trust",
            json!({"taskId":self.id,"trusted":answer=="Trust this project"}),
        )
        .await?;
        Ok(())
    }
    pub(super) async fn attach(&mut self, path: Option<&Path>) -> Result<()> {
        ensure!(self.files.len() < 16, "Attach at most 16 images.");
        let f = if let Some(p) = path {
            attach_file(&self.id, p).await?
        } else {
            clipboard(&self.id).await?
        };
        self.toast(&format!(
            "Attached {}. /images to preview or remove.",
            text(&f, "name")
        ));
        self.files.push(f);
        Ok(())
    }
    fn images(&mut self) -> Result<()> {
        ensure!(
            !self.files.is_empty(),
            "No pending images. Use /paste or /attach to add one."
        );
        let id = self.choose(
            "Pending images",
            self.files
                .iter()
                .map(|f| item(text(f, "id"), text(f, "name"), text(f, "mimeType")))
                .collect(),
        )?;
        self.preview.clear();
        if self.choose("Image", options(&["Preview", "Remove from message"]))?
            == "Remove from message"
        {
            self.files.retain(|f| f["id"] != id);
            return Ok(());
        }
        ensure!(safe(&id) && safe(&self.id), "Invalid attachment");
        let bytes = fs::read(
            home()
                .join("attachments")
                .join(&self.id)
                .join(id)
                .join("content"),
        )?;
        let mut reader =
            image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format()?;
        let mut limits = image::Limits::default();
        limits.max_alloc = Some(128 * 1024 * 1024);
        reader.limits(limits);
        let (w, h) = term::size()?;
        let image = reader
            .decode()?
            .thumbnail(
                w.saturating_sub(2).clamp(1, 60).into(),
                h.saturating_sub(9).clamp(1, 16) as u32 * 2,
            )
            .to_rgb8();
        for y in (0..image.height()).step_by(2) {
            let mut line = " ".to_owned();
            for x in 0..image.width() {
                let [a, b, c] = image.get_pixel(x, y).0;
                let [d, e, f] = image.get_pixel(x, (y + 1).min(image.height() - 1)).0;
                line.push_str(&format!("\x1b[38;2;{a};{b};{c};48;2;{d};{e};{f}m▀"));
            }
            self.preview.push(line + RESET)
        }
        Ok(())
    }
    pub(super) async fn submit(&mut self, line: &str, editor: &mut Editor) -> Result<()> {
        let (cmd, arg) = line.split_once(' ').unwrap_or((line, ""));
        let arg = arg.trim();
        self.until = 0;
        match cmd {
            "/help" => {
                let cmd = self.choose("Commands · choose to insert", commands())?;
                editor.set(cmd + " ")
            }
            "/trust" if arg.is_empty() => self.trust().await?,
            "/trust" => {
                ensure!(matches!(arg, "yes" | "no"), "Use /trust yes or /trust no");
                call("task.trust", json!({"taskId":self.id,"trusted":arg=="yes"})).await?;
            }
            "/session" => {
                let ws = text(&self.view["task"], "workspace");
                self.toast(&format!(
                    "Session: {} · {}",
                    self.id,
                    if ws.is_empty() {
                        "No project selected"
                    } else {
                        ws
                    }
                ))
            }
            "/tasks" | "/resume" | "/assistant" | "/new" | "/clear" | "/activity" => {
                let next = match cmd {
                    "/resume" if !arg.is_empty() => arg.into(),
                    "/tasks" | "/resume" => self.session(cmd == "/resume").await?,
                    "/assistant" => {
                        text(&call("assistant.open", json!({})).await?, "id").to_owned()
                    }
                    "/activity" => {
                        let v = call("assistant.overview", json!({})).await?;
                        self.choose(
                            "Assistant activity",
                            rows(&v["runs"])
                                .map(|r| item(text(r, "id"), text(r, "title"), text(r, "status")))
                                .collect(),
                        )?
                    }
                    _ => self.create(arg).await?,
                };
                self.select(next, editor).await?
            }
            "/memory" => {
                let v = call("assistant.overview", json!({})).await?;
                self.inspect(
                    "Assistant memory",
                    &rows(&v["memories"])
                        .map(|r| format!("• {}", text(r, "text")))
                        .collect::<Vec<_>>()
                        .join("\n"),
                )?
            }
            "/attach" => self.attach(Some(&self.path(arg))).await?,
            "/paste" => self.attach(None).await?,
            "/images" if arg == "clear" => {
                self.files.clear();
                self.preview.clear()
            }
            "/images" => self.images()?,
            "/name" => {
                let name = if arg.is_empty() {
                    self.ask(
                        "Rename conversation",
                        &text(&self.view["task"], "title").to_owned(),
                        false,
                    )?
                } else {
                    arg.into()
                };
                call("task.rename", json!({"taskId":self.id,"title":name})).await?;
            }
            "/stop" => {
                call("task.stop", json!({"taskId":self.id})).await?;
                self.toast("Stopping…")
            }
            "/skills" => {
                let list = call("skill.list", json!({"taskId":self.id})).await?;
                let mut choices = rows(&list)
                    .map(|s| {
                        item(
                            text(s, "id"),
                            text(s, "name"),
                            if s["enabled"] == true {
                                "Enabled"
                            } else {
                                "Disabled"
                            },
                        )
                    })
                    .collect::<Vec<_>>();
                choices.push(item("", "Install Skill package…", ""));
                let id = self.choose("Agent Skills", choices)?;
                if id.is_empty() {
                    let source = self.ask("Skill package source", "", false)?;
                    install_skill(&self.path(&source))?
                } else {
                    let enabled = rows(&list)
                        .find(|s| s["id"] == id)
                        .context("Unknown skill")?["enabled"]
                        != true;
                    call("skill.toggle", json!({"id":id,"enabled":enabled})).await?;
                }
                self.toast("Skill updated. Available on the next run without restarting.")
            }
            "/processes" => {
                let list = call("background.list", json!({})).await?;
                let pid = self.choose(
                    "Background processes",
                    rows(&list)
                        .map(|j| {
                            item(
                                text(j, "id"),
                                j["label"].as_str().unwrap_or(text(j, "id")),
                                text(j, "state"),
                            )
                        })
                        .collect(),
                )?;
                let j = rows(&list)
                    .find(|j| j["id"] == pid)
                    .context("Unknown process")?;
                let read = self.choose("Process", options(&["View output", "Stop process"]))?
                    == "View output";
                let v = call(
                    if read {
                        "background.read"
                    } else {
                        "background.stop"
                    },
                    json!({"taskId":j["taskId"],"id":pid}),
                )
                .await?;
                if read {
                    self.inspect("Process output", text(&v, "output"))?
                }
            }
            "/providers" => self.providers().await?,
            "/connect" | "/login" if arg.is_empty() => {
                let pid = self.provider(None).await?;
                self.configure_model(Some(pid)).await?
            }
            "/model" if arg.is_empty() => self.configure_model(None).await?,
            "/model" | "/connect" => {
                let (p, m) = arg.split_once(' ').context("Specify provider and model")?;
                if cmd == "/connect" {
                    let v = configure(p, m).await?;
                    self.select_model(text(&v, "providerId"), m).await?
                } else {
                    self.select_model(p, m).await?
                }
            }
            "/desktop" => {
                open_desktop(&self.id)?;
                self.toast("Opening this task in Shun Desktop. It continues running here.")
            }
            _ => {
                let (msg, mode) = match cmd {
                    "/queue" => (arg, "followUp"),
                    "/interrupt" => (arg, "interrupt"),
                    "/steer" => (arg, "steer"),
                    "/continue" => (
                        if arg.is_empty() {
                            "Continue the current task."
                        } else {
                            arg
                        },
                        "steer",
                    ),
                    _ if cmd.starts_with('/') => {
                        bail!("Unknown command. Use /help to choose a command.")
                    }
                    _ => (line, "steer"),
                };
                ensure!(
                    !msg.trim().is_empty() || !self.files.is_empty(),
                    "Enter a message"
                );
                if text(&self.view["task"], "model").is_empty() {
                    self.configure_model(None).await?
                }
                if !text(&self.view["task"], "workspace").is_empty()
                    && self.view["task"]["trusted"].is_null()
                {
                    self.trust().await?
                }
                let ids = self.files.iter().map(|f| &f["id"]).collect::<Vec<_>>();
                let receipt = call(
                    "task.input",
                    json!({"taskId":self.id,"text":msg,"attachments":ids,"mode":mode}),
                )
                .await?;
                if receipt["delivery"] == "queued" {
                    self.toast("Queued for the next model turn.")
                }
                self.files.clear();
                self.preview.clear();
                self.scroll = None;
                editor.submitted()
            }
        }
        Ok(())
    }
}
