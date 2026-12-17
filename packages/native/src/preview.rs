use super::*;
use futures_util::{SinkExt, StreamExt};
use tokio_tungstenite::{WebSocketStream, tungstenite::Message};

pub fn enabled() -> bool {
    // Standalone terminal distributions have no desktop resource directory.
    if resources().is_err() {
        return true;
    }
    plugins::packages().is_ok_and(|items| plugins::preview(&items))
}

pub fn saved_page(cwd: &Path, path: &str) -> Option<String> {
    target(cwd, path, &[]).ok()?;
    let args = json!({"url":path,"screenshot":true});
    Some(format!(
        "Saved. Test this page directly in Browser Preview with browser_debug {args}, then continue on the same page with browser_preview_act. Both accept steps for related checks."
    ))
}

pub fn register(tools: &mut Vec<V>) {
    let wait = json!({"type":"integer","minimum":0,"maximum":5000});
    let shot = json!({"type":"boolean"});
    let url = json!({"type":"string","minLength":1,"maxLength":2048});
    let string = json!({"type":"string","maxLength":20000});
    let steps = json!({"type":"array","maxItems":8,"items":{"type":"object","required":["type"],"additionalProperties":false,"properties":{
        "type":{"type":"string","enum":["press","click","wait"]},"selector":string,"key":string,"x":{"type":"number"},"y":{"type":"number"},"wait_ms":{"type":"integer","maximum":1500,"minimum":0}
    }}});
    tools.push(json!({"type":"function","function":{
        "name":"browser_debug","description":"Open or inspect a local page in this task's Browser Preview. Serve a workspace HTML path on a task-owned HTTP port, or a loopback URL registered with background_start preview_url. Returns page text, controls, errors, network and optional screenshot attachment ID. Reloads local HTML files. Include steps to test a sequence in one call. Each step returns text, canvas fingerprints and errors. Use browser_preview_act for further interactions.",
        "parameters":{"type":"object","additionalProperties":false,"required":["url"],"properties":{
            "url":url,"wait_ms":wait,"screenshot":shot,
            "steps":steps,
            "include":{"type":"array","maxItems":5,"items":{"type":"string","enum":["dom","console","network","storage","performance"]}},
            "profile_ms":{"type":"integer","minimum":250,"maximum":5000},
            "viewport":{"type":"object","additionalProperties":false,"required":["width","height"],"properties":{
                "width":{"type":"integer","minimum":240,"maximum":3840},"height":{"type":"integer","minimum":240,"maximum":2160},"label":string}}
        }}
    }}));
    tools.push(json!({"type":"function","function":{
        "name":"browser_preview_act","description":"Interact with the same local Browser Preview, then inspect its state. Use a ref or CSS selector for controls or x,y for canvas clicks. Use press with a key for keyboard input. Optional steps run after action without reloading. beforeSteps contains the state before each step, followed by the final result.",
        "parameters":{"type":"object","additionalProperties":false,"required":["action"],"properties":{
            "wait_ms":wait,"screenshot":shot,"steps":steps,"action":{"type":"object","additionalProperties":false,"required":["type"],"properties":{
              "type":{"type":"string","enum":["click","press","fill","select","refresh","scroll","navigate","back","forward"]},
              "ref":string,"selector":string,"value":string,"url":url,"key":string,"x":{"type":"number"},"y":{"type":"number"}
            }}
        }}
    }}));
}

pub fn local_origin(raw: &str) -> Result<String> {
    let u = reqwest::Url::parse(raw)?;
    ensure!(
        matches!(u.scheme(), "http" | "https")
            && matches!(u.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))
            && u.username().is_empty()
            && u.password().is_none(),
        "Expected a local preview URL"
    );
    Ok(u.origin().ascii_serialization())
}

pub async fn check_available(raw: &str) -> Result<()> {
    local_origin(raw)?;
    let url = reqwest::Url::parse(raw)?;
    let port = url
        .port_or_known_default()
        .context("Missing preview port")?;
    let host = url.host_str().unwrap().trim_matches(['[', ']']);
    ensure!(
        tokio::net::TcpStream::connect((host, port)).await.is_err(),
        "Preview port already in use. Choose an unused port."
    );
    Ok(())
}

pub async fn ready(raw: &str) -> Result<()> {
    let url = reqwest::Url::parse(raw)?;
    let port = url
        .port_or_known_default()
        .context("Missing preview port")?;
    let host = url.host_str().unwrap().trim_matches(['[', ']']);
    for _ in 0..50 {
        if tokio::net::TcpStream::connect((host, port)).await.is_ok() {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    bail!("Preview server is not ready. Check background_output.")
}

fn target(cwd: &Path, raw: &str, origins: &[String]) -> Result<String> {
    if let Ok(origin) = local_origin(raw) {
        ensure!(
            origins.contains(&origin),
            "Register this server with background_start preview_url first"
        );
        return Ok(reqwest::Url::parse(raw)?.to_string());
    }
    let path = if raw.starts_with("file:") {
        reqwest::Url::parse(raw)?
            .to_file_path()
            .ok()
            .context("Invalid preview path")?
    } else {
        cwd.join(raw)
    };
    let path = path.canonicalize()?;
    ensure!(
        path.starts_with(cwd.canonicalize()?)
            && path.is_file()
            && matches!(
                path.extension().and_then(|x| x.to_str()),
                Some("html" | "htm")
            ),
        "Choose a workspace HTML file"
    );
    Ok(reqwest::Url::from_file_path(path)
        .ok()
        .context("Invalid file")?
        .to_string())
}

pub struct Page {
    child: tokio::process::Child,
    _profile: tempfile::TempDir,
    socket: WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>,
    seq: u64,
    events: std::collections::VecDeque<V>,
    last: std::time::Instant,
}

fn executable() -> Result<PathBuf> {
    let mut paths = vec![
        PathBuf::from("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"),
        PathBuf::from("/Applications/Chromium.app/Contents/MacOS/Chromium"),
    ];
    for env_name in ["PROGRAMFILES", "PROGRAMFILES(X86)", "LOCALAPPDATA"] {
        if let Some(root) = env::var_os(env_name) {
            for name in [
                "Google/Chrome/Application/chrome.exe",
                "Microsoft/Edge/Application/msedge.exe",
            ] {
                paths.push(PathBuf::from(&root).join(name));
            }
        }
    }
    for dir in env::split_paths(&env::var_os("PATH").unwrap_or_default()) {
        for name in [
            "google-chrome",
            "chromium",
            "chromium-browser",
            "microsoft-edge",
        ] {
            paths.push(dir.join(name))
        }
    }
    paths
        .into_iter()
        .find(|p| p.is_file())
        .context("Browser Preview requires an installed Chromium browser")
}

impl Page {
    async fn launch(headless: bool) -> Result<Self> {
        let profile = tempfile::tempdir()?;
        let mut cmd = tokio::process::Command::new(executable()?);
        cmd.kill_on_drop(true)
            .args([
                "--no-first-run",
                "--no-default-browser-check",
                "--disable-background-networking",
                "--disable-sync",
                "--remote-debugging-port=0",
                "--app=about:blank",
            ])
            .arg(format!("--user-data-dir={}", profile.path().display()))
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        if headless {
            cmd.arg("--headless=new");
        }
        let mut child = cmd.spawn()?;
        let client = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        let socket = loop {
            ensure!(child.try_wait()?.is_none(), "Browser Preview closed");
            tokio::time::sleep(Duration::from_millis(80)).await;
            let Ok(port) = fs::read_to_string(profile.path().join("DevToolsActivePort")) else {
                continue;
            };
            let port = port
                .lines()
                .next()
                .context("Missing preview port")?
                .parse::<u16>()?;
            let Ok(res) = client
                .get(format!("http://127.0.0.1:{port}/json/list"))
                .send()
                .await
            else {
                continue;
            };
            let targets = res.json::<Vec<V>>().await?;
            if let Some(t) = targets.iter().find(|v| v["type"] == "page") {
                let url = format!("ws://127.0.0.1:{port}/devtools/page/{}", text(t, "id"));
                break tokio_tungstenite::connect_async(url).await?.0;
            }
        };
        let mut page = Self {
            child,
            _profile: profile,
            socket,
            seq: 0,
            events: Default::default(),
            last: std::time::Instant::now(),
        };
        for op in ["Page.enable", "Runtime.enable", "Network.enable"] {
            page.call(op, json!({})).await?;
        }
        Ok(page)
    }
    async fn call(&mut self, method: &str, params: V) -> Result<V> {
        self.seq += 1;
        self.socket
            .send(Message::Text(
                json!({"id":self.seq,"method":method,"params":params})
                    .to_string()
                    .into(),
            ))
            .await?;
        while let Some(msg) = self.socket.next().await {
            let Message::Text(s) = msg? else { continue };
            let mut v: V = serde_json::from_str(&s)?;
            if v["id"] == self.seq {
                ensure!(
                    v["error"].is_null(),
                    "Preview failed: {}",
                    v["error"]["message"]
                );
                return Ok(v["result"].take());
            }
            let p = &v["params"];
            let event = match text(&v, "method") {
                "Runtime.exceptionThrown" => {
                    json!({"error":p["exceptionDetails"]["exception"]["description"]})
                }
                "Runtime.consoleAPICalled" => {
                    json!({"console":p["type"],"args":p["args"].as_array().into_iter().flatten().take(8).map(|a|&a["value"]).collect::<Vec<_>>()})
                }
                "Network.responseReceived" => {
                    json!({"url":p["response"]["url"],"status":p["response"]["status"]})
                }
                "Network.loadingFailed" => json!({"failed":p["errorText"]}),
                _ => continue,
            };
            if self.events.len() == 32 {
                self.events.pop_front();
            }
            let mut event = event;
            for field in event.as_object_mut().unwrap().values_mut() {
                if field.to_string().len() > 500 {
                    *field = json!(field.to_string().chars().take(500).collect::<String>());
                }
            }
            self.events.push_back(event);
        }
        bail!("Browser Preview closed")
    }
    async fn eval(&mut self, expression: &str) -> Result<V> {
        let mut result = self
            .call(
                "Runtime.evaluate",
                json!({"expression":expression,"returnByValue":true}),
            )
            .await?;
        ensure!(
            result["exceptionDetails"].is_null(),
            "Preview interaction failed: {}",
            result["result"]["description"]
        );
        Ok(result["result"]["value"].take())
    }
    async fn act(&mut self, a: &V) -> Result<()> {
        let kind = text(a, "type");
        match kind {
            "refresh" => {
                self.call("Page.reload", json!({"ignoreCache":true}))
                    .await?;
            }
            "back" | "forward" => {
                self.eval(&format!("history.{kind}()")).await?;
            }
            "press" => {
                if a["selector"].is_string() || a["ref"].is_string() {
                    self.eval(&format!(r#"(()=>{{const a={a}; const el=a.ref?window.__shunControls?.[a.ref.startsWith('c')?Number(a.ref.slice(1))-1:a.ref]:document.querySelector(a.selector); el.focus();}})()"#)).await?;
                }
                let raw = a["key"].as_str().context("Missing key")?;
                let key = match raw {
                    "Space" | "Spacebar" => " ",
                    _ => raw,
                };
                let code = match key {
                    " " => "Space".to_string(),
                    k if k.len() == 1 && k.as_bytes()[0].is_ascii_alphabetic() => {
                        format!("Key{}", k.to_ascii_uppercase())
                    }
                    k if k.len() == 1 && k.as_bytes()[0].is_ascii_digit() => format!("Digit{k}"),
                    _ => key.to_string(),
                };
                for op in ["keyDown", "keyUp"] {
                    self.call(
                        "Input.dispatchKeyEvent",
                        json!({"type":op,"key":key,"code":code}),
                    )
                    .await?;
                }
            }
            "scroll" => {
                self.call("Input.dispatchMouseEvent",json!({"type":"mouseWheel","x":1,"y":1,"deltaX":a["x"].as_f64().unwrap_or(0.),"deltaY":a["y"].as_f64().unwrap_or(0.)})).await?;
            }
            "click" | "select" | "fill" => {
                let pos = if a["x"].is_number() && a["y"].is_number() && kind == "click" {
                    a.clone()
                } else {
                    self.eval(&format!(r#"(()=>{{
                        const a={a}, el=a.ref ? window.__shunControls?.[a.ref.startsWith('c')?Number(a.ref.slice(1))-1:a.ref] : document.querySelector(a.selector);
                        if(!el?.isConnected)throw Error('Control unavailable');
                        el.scrollIntoView({{block:'center'}});
                        if(a.type!=='click'){{
                          el.focus(); el.value=a.value;
                          for(const type of ['input','change'])el.dispatchEvent(new Event(type,{{bubbles:true}}));
                        }}
                        const r=el.getBoundingClientRect();return {{x:r.x+r.width/2,y:r.y+r.height/2}};
                    }})()"#)).await?
                };
                if kind == "click" {
                    for op in ["mousePressed", "mouseReleased"] {
                        self.call("Input.dispatchMouseEvent",json!({"type":op,"x":pos["x"],"y":pos["y"],"button":"left","clickCount":1})).await?;
                    }
                }
            }
            _ => bail!("Unknown preview action"),
        }
        Ok(())
    }
    async fn inspect(
        &mut self,
        cwd: &Path,
        origins: &[String],
        args: &V,
        shots: &Path,
    ) -> Result<V> {
        let action = &args["action"];
        let url = if action["type"] == "navigate" {
            action["url"].as_str().context("Missing URL")?
        } else {
            text(args, "url")
        };
        if let Some(view) = args.get("viewport") {
            self.call("Emulation.setDeviceMetricsOverride",json!({"width":view["width"],"height":view["height"],"mobile":false,"deviceScaleFactor":1})).await?;
        }
        let current = self.eval("location.href").await?;
        if !url.is_empty() {
            let dst = target(cwd, url, origins)?;
            if args["reload"] == true
                || current != dst
                || action["type"] == "navigate"
                || dst.starts_with("file:")
            {
                if local_origin(&dst).is_ok() {
                    ready(&dst).await?;
                }
                self.events.clear();
                let res = self.call("Page.navigate", json!({"url":dst})).await?;
                ensure!(
                    res["errorText"].is_null(),
                    "Could not load preview: {}",
                    res["errorText"]
                );
            }
        } else {
            target(cwd, current.as_str().context("Missing page")?, origins)?;
            ensure!(
                self.eval("!!document.querySelector('input[type=password]')")
                    .await?
                    != true,
                "auth_required"
            );
            if !action.is_null() {
                self.act(action).await?;
            }
        }
        tokio::time::sleep(Duration::from_millis(
            args["wait_ms"].as_u64().unwrap_or(200),
        ))
        .await;
        let current = self.eval("location.href").await?;
        target(cwd, current.as_str().context("Missing page")?, origins)?;
        ensure!(
            self.eval("!!document.querySelector('input[type=password]')")
                .await?
                != true,
            "auth_required"
        );
        let mut snapshot=self.eval(r#"(()=>{
            const controls=Array.from(document.querySelectorAll('button,a,input,textarea,select,canvas,[role=button]')).slice(0,60);
            window.__shunControls=controls;
          const canvas=Array.from(document.querySelectorAll('canvas')).slice(0,4).map(el=>{
            try {
              const copy=document.createElement('canvas');copy.width=copy.height=96;
              const ctx=copy.getContext('2d');ctx.drawImage(el,0,0,96,96);
              const hash=ctx.getImageData(0,0,96,96).data.reduce((h,n)=>Math.imul(h^n,16777619),2166136261);
              return {width:el.width,height:el.height,fingerprint:(hash>>>0).toString(16)}
            }catch{return {unreadable:true}}
          });
            return {canvas,visibility:document.visibilityState,url:location.href,title:document.title.slice(0,200),text:document.body?.innerText.slice(0,4000),
              viewport:[innerWidth,innerHeight],load_ms:performance.getEntriesByType('navigation')[0]?.loadEventEnd,
              controls:controls.map((el,i)=>({ref:'c'+(i+1),tag:el.tagName,label:(el.getAttribute('aria-label')||el.innerText||el.id||'').slice(0,100)}))}
        })()"#).await?;
        let include = |k: &str| {
            args["include"]
                .as_array()
                .filter(|a| !a.is_empty())
                .map_or(matches!(k, "dom" | "console" | "network"), |a| {
                    a.iter().any(|v| v == k)
                })
        };
        if !include("dom") {
            snapshot
                .as_object_mut()
                .unwrap()
                .retain(|k, _| matches!(k.as_str(), "title" | "url" | "viewport"));
        }
        if include("storage") {
            snapshot["storage"]=self.eval("({local:Object.keys(localStorage).slice(0,50).map(k=>k.slice(0,80)),session:Object.keys(sessionStorage).slice(0,50).map(k=>k.slice(0,80))})").await?;
        }
        if include("performance") || args["profile_ms"].is_number() {
            if let Some(ms) = args["profile_ms"].as_u64() {
                tokio::time::sleep(Duration::from_millis(ms)).await;
            }
            snapshot["performance"]=self.eval("({duration:performance.now(),resources:performance.getEntriesByType('resource').length,paint:performance.getEntriesByType('paint').map(p=>p.toJSON())})").await?;
        }
        for group in ["console", "network"] {
            if include(group) {
                snapshot[group] = json!(
                    self.events
                        .iter()
                        .filter(|e| (e.get("console").is_some() || e.get("error").is_some())
                            == (group == "console"))
                        .collect::<Vec<_>>()
                );
            }
        }
        if args["screenshot"] == true {
            let shot = self
                .call("Page.captureScreenshot", json!({"format":"png"}))
                .await?;
            fs::create_dir_all(shots)?;
            let path = shots.join(format!("{}.png", uid()));
            fs::write(&path, B64.decode(text(&shot, "data"))?)?;
            snapshot["screenshot"] = json!(path);
        }
        Ok(snapshot)
    }
}

#[cfg(target_os = "macos")]
async fn embedded(id: &str, cwd: &Path, args: &V, origins: &[String]) -> Result<Option<V>> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut stream =
        match tokio::net::UnixStream::connect(home().join("desktop-preview.sock")).await {
            Ok(s) => s,
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::NotFound | std::io::ErrorKind::ConnectionRefused
                ) =>
            {
                return Ok(None);
            }
            Err(e) => return Err(e.into()),
        };
    let raw = if args["action"]["type"] == "navigate" {
        args["action"]["url"].as_str()
    } else {
        args["url"].as_str()
    };
    let url = raw.map(|s| target(cwd, s, origins)).transpose()?;
    let req = json!({"id":id,"root":cwd.canonicalize()?,"args":args,"url":url,"origins":origins});
    stream.write_all(format!("{req}\n").as_bytes()).await?;
    let mut bytes = Vec::new();
    stream.take(32000000).read_to_end(&mut bytes).await?;
    let mut out: V = serde_json::from_slice(&bytes)?;
    if let Some(err) = out["error"].as_str() {
        bail!("{err}")
    }
    target(cwd, text(&out, "url"), origins)?;
    let fields = out.as_object_mut().context("Invalid page")?;
    if let Some(png) = fields.remove("png") {
        let dir = home().join("previews").join(id);
        fs::create_dir_all(&dir)?;
        let path = dir.join(format!("{}.png", uid()));
        fs::write(
            &path,
            B64.decode(png.as_str().context("Invalid screenshot")?)?,
        )?;
        fields.insert("screenshot".into(), json!(path));
    }
    fields.retain(|key, _| {
        let group = match key.as_str() {
            "title" | "url" | "viewport" | "canvas" | "visibility" | "screenshot" => return true,
            "text" | "controls" | "load_ms" => "dom",
            "performance" if args["profile_ms"].is_number() => return true,
            k => k,
        };
        args["include"]
            .as_array()
            .filter(|a| !a.is_empty())
            .map_or(matches!(group, "dom" | "network" | "console"), |a| {
                a.iter().any(|v| v == group)
            })
    });
    Ok(Some(out))
}

pub async fn execute(db: &Shared, id: &str, cwd: &Path, name: &str, args: &V) -> Result<V> {
    // A desktop reload and an agent interaction share one task-owned page.
    let lock = {
        let mut state = db.lock().unwrap();
        state
            .preview_locks
            .retain(|_, lock| lock.strong_count() > 0);
        let slot = state.preview_locks.entry(id.to_owned()).or_default();
        slot.upgrade().unwrap_or_else(|| {
            let lock = Arc::new(tokio::sync::Mutex::new(()));
            *slot = Arc::downgrade(&lock);
            lock
        })
    };
    let _guard = lock.lock().await;
    let Some(steps) = args["steps"].as_array().filter(|a| !a.is_empty()) else {
        return inspect_once(db, id, cwd, name, args).await;
    };
    ensure!(steps.len() <= 8, "Too many actions");
    let mut first = args.clone();
    first.as_object_mut().unwrap().remove("steps");
    first["screenshot"] = json!(false);
    first["include"] = json!(["dom", "console"]);
    let mut result = inspect_once(db, id, cwd, name, &first).await?;
    let mut observations = Vec::new();
    for (i, step) in steps.iter().enumerate() {
        observations.push(json!({"title":result["title"],"text":result["text"],"canvas":result["canvas"],"console":result["console"],"visibility":result["visibility"]}));
        let mut next = json!({"wait_ms":step["wait_ms"].as_u64().unwrap_or(250),"screenshot":i+1==steps.len()&&args["screenshot"]==true});
        if step["type"] != "wait" {
            next["action"] = step.clone()
        }
        if i + 1 == steps.len() && args["include"].is_array() {
            next["include"] = args["include"].clone()
        }
        result = inspect_once(db, id, cwd, "browser_preview_act", &next)
            .await
            .map_err(|err| {
                anyhow::anyhow!(
                    "Preview step {} failed after {} completed steps: {err}",
                    i + 1,
                    i
                )
            })?;
    }
    result["beforeSteps"] = json!(observations);
    Ok(result)
}
async fn inspect_once(db: &Shared, id: &str, cwd: &Path, name: &str, args: &V) -> Result<V> {
    let mut request = args.clone();
    let (mut page, origins) = {
        let mut state = db.lock().unwrap();
        let mut origins = state
            .jobs
            .values()
            .filter(|j| j["taskId"] == id && j["state"] == "running")
            .filter_map(|j| local_origin(text(j, "preview_url")).ok())
            .collect::<Vec<_>>();
        let navigate = args["action"]["type"] == "navigate";
        if name == "browser_debug" || navigate {
            let raw = if navigate {
                text(&args["action"], "url")
            } else {
                text(args, "url")
            };
            if local_origin(raw).is_err() {
                let file = reqwest::Url::parse(&target(cwd, raw, &[])?)?
                    .to_file_path()
                    .ok()
                    .context("Invalid file")?;
                let url = preview_host::Host::serve(&mut state.hosts, id, &file)?;
                if navigate {
                    request["action"]["url"] = json!(url)
                } else {
                    request["url"] = json!(url)
                }
                request["reload"] = json!(true);
            }
        }
        if let Some(host) = state.hosts.get(id) {
            origins.push(host.origin.clone())
        }
        if name == "browser_debug" {
            target(cwd, text(&request, "url"), &origins)?;
        }
        (state.previews.remove(id), origins)
    };
    let args = &request;
    tokio::time::timeout(Duration::from_secs(20), async {
        #[cfg(target_os = "macos")]
        if let Some(result) = embedded(id, cwd, args, &origins).await? {
            return Ok(result);
        }
        if let Some(existing) = page.as_mut()
            && existing.child.try_wait()?.is_some()
        {
            page = None;
        }
        let mut page = match page {
            Some(p) => p,
            _ if name == "browser_debug" => Page::launch(true).await?,
            _ => bail!("Open a local page with browser_debug first"),
        };
        if name == "browser_debug" {
            page.call("Page.bringToFront", json!({})).await?;
        }
        let result = page
            .inspect(cwd, &origins, args, &home().join("previews").join(id))
            .await;
        page.last = std::time::Instant::now();
        let stamp = page.last;
        if page.child.try_wait()?.is_none() {
            {
                let mut state = db.lock().unwrap();
                if !state.tasks.contains_key(id) {
                    bail!("Task closed");
                }
                state.previews.insert(id.to_owned(), page);
            }
            let weak = Arc::downgrade(db);
            let key = id.to_owned();
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_secs(900)).await;
                if let Some(db) = weak.upgrade() {
                    let mut s = db.lock().unwrap();
                    if s.previews.get(&key).is_some_and(|p| p.last == stamp) {
                        s.previews.remove(&key);
                    }
                }
            });
        }
        result
    })
    .await
    .context("Browser Preview timed out")?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn interaction_batch_validates_each_step() {
        let mut specs = Vec::new();
        register(&mut specs);
        let check = |steps: V| {
            tools::validate(
                "browser_debug",
                &specs[0]["function"]["parameters"],
                &json!({"url":"index.html","steps":steps}),
            )
        };
        assert!(
            check(json!([{"type":"press","key":"Space"},{"type":"wait","wait_ms":300}])).is_ok()
        );
        assert!(check(json!([{"type":"wait","wait_ms":9999}])).is_err());
        assert!(check(json!([{"type":"navigate","url":"https://example.org"}])).is_err());
        assert!(check(json!(vec![json!({"type":"wait"}); 9])).is_err());
    }
    #[test]
    fn scope_and_schema() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        ensure!(target(tmp.path(), "https://example.org", &[]).is_err());
        ensure!(target(tmp.path(), "http://localhost:1234", &[]).is_err());
        ensure!(
            target(
                tmp.path(),
                "http://localhost:1234/test",
                &["http://localhost:1234".to_owned()]
            )
            .is_ok()
        );
        let mut tools = vec![];
        register(&mut tools);
        let schema = &tools[1]["function"]["parameters"];
        ensure!(
            tools::validate(
                "browser_preview_act",
                schema,
                &json!({"action":{"type":"unknown"}})
            )
            .is_err()
        );
        tools::validate(
            "browser_preview_act",
            schema,
            &json!({"action":{"type":"click","ref":"c1"}}),
        )?;
        Ok(())
    }
    #[tokio::test]
    #[ignore = "requires a local Chromium browser"]
    async fn browser_roundtrip() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let cwd = tmp.path();
        fs::write(
            cwd.join("index.html"),
            r#"<button onclick="this.textContent='clicked'">start</button><script>onkeydown=e=>document.title=e.code;console.error('test error');throw Error('page failure')</script>"#,
        )?;
        let mut p = tokio::time::timeout(Duration::from_secs(12), Page::launch(true)).await??;
        let first=p.inspect(cwd,&[],&json!({"url":"index.html","viewport":{"width":420,"height":600},"screenshot":true}),cwd).await?;
        assert_eq!(first["viewport"], json!([420, 600]));
        assert!(first["console"].to_string().contains("page failure"));
        assert!(first["console"].to_string().contains("test error"));
        assert!(image::open(text(&first, "screenshot"))?.width() == 420);
        let click = p
            .inspect(
                cwd,
                &[],
                &json!({"action":{"type":"click","ref":"c1"}}),
                cwd,
            )
            .await?;
        assert_eq!(click["text"], "clicked");
        let key = p
            .inspect(
                cwd,
                &[],
                &json!({"action":{"type":"press","key":"ArrowUp"}}),
                cwd,
            )
            .await?;
        assert_eq!(key["text"], "clicked");
        assert_eq!(key["title"], "ArrowUp");
        for (key, code) in [("w", "KeyW"), ("Space", "Space")] {
            let view = p
                .inspect(cwd, &[], &json!({"action":{"type":"press","key":key}}), cwd)
                .await?;
            assert_eq!(view["title"], code);
        }
        fs::write(cwd.join("index.html"), "<title>Updated</title>")?;
        assert!(
            saved_page(cwd, "index.html")
                .unwrap()
                .contains("browser_debug")
        );
        let updated = p
            .inspect(cwd, &[], &json!({"url":"index.html"}), cwd)
            .await?;
        assert_eq!(updated["title"], "Updated");
        Ok(())
    }
}
