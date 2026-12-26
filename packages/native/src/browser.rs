use super::*;
use futures_util::{SinkExt, StreamExt};
use tokio_tungstenite::{
    accept_hdr_async,
    tungstenite::{
        Message,
        handshake::server::{ErrorResponse, Request, Response},
    },
};
fn authorize(req: &Request, res: Response) -> std::result::Result<Response, ErrorResponse> {
    match req.headers().get("origin").and_then(|h| h.to_str().ok()) {
        Some(
            "chrome-extension://gdnbifehjpmpkhngchhjiiijikgokfdh"
            | "chrome-extension://nlgfkakigbblngkkfbjjcnelmnnacbnb",
        ) if matches!(req.uri().path(), "/" | "/permission-probe") => Ok(res),
        _ => Err(tokio_tungstenite::tungstenite::http::Response::builder()
            .status(403)
            .body(None)
            .unwrap()),
    }
}
type Call = (V, oneshot::Sender<V>);
type Channel = mpsc::Sender<Call>;
use tokio::sync::oneshot;
static CHANNEL: Mutex<Option<Channel>> = Mutex::new(None);
pub async fn listen() {
    for port in 32124..32134 {
        let Ok(server) = tokio::net::TcpListener::bind(("127.0.0.1", port)).await else {
            continue;
        };
        while let Ok((stream, _)) = server.accept().await {
            tokio::spawn(async move {
                let mut probe = false;
                let Ok(Ok(mut ws)) = tokio::time::timeout(
                    Duration::from_secs(5),
                    accept_hdr_async(stream, |req: &Request, res: Response| {
                        probe = req.uri().path() == "/permission-probe";
                        authorize(req, res)
                    }),
                )
                .await
                else {
                    return;
                };
                if probe {
                    let _ = ws.close(None).await;
                    return;
                }
                let (sender, mut queue) = mpsc::channel::<Call>(8);
                let mut pending = HashMap::<String, oneshot::Sender<V>>::new();
                loop {
                    let message = tokio::select! {
                        Some((request,tx)) = queue.recv() => {
                            if tx.is_closed() { continue }
                            pending.retain(|_,reply| !reply.is_closed());
                            pending.insert(text(&request,"id").to_owned(),tx);
                            if ws.send(Message::Text(request.to_string().into())).await.is_err() {break}
                            continue
                        }
                        incoming = tokio::time::timeout(Duration::from_secs(45),ws.next()) => {
                            let Ok(Some(Ok(message)))=incoming else {break};
                            message
                        }
                    };
                    let Message::Text(s) = message else {
                        if message.is_close() {
                            break;
                        }
                        continue;
                    };
                    let Ok(frame) = serde_json::from_str::<V>(&s) else {
                        break;
                    };
                    let answer = match text(&frame, "type") {
                        "hello" if frame["browser"] == "chrome" => {
                            let mut slot = CHANNEL.lock().unwrap();
                            if slot.as_ref().is_some_and(|other| {
                                !other.same_channel(&sender) && !other.is_closed()
                            }) {
                                break;
                            }
                            *slot = Some(sender.clone());
                            json!({"type":"hello.ack","heartbeat":true})
                        }
                        "heartbeat" => {
                            json!({"type":"heartbeat.ack","at":jiff::Timestamp::now().as_millisecond()})
                        }
                        _ => {
                            if let Some(reply) = pending.remove(text(&frame, "id")) {
                                let _ = reply.send(frame);
                            }
                            continue;
                        }
                    };
                    if ws
                        .send(Message::Text(answer.to_string().into()))
                        .await
                        .is_err()
                    {
                        break;
                    }
                }
            });
        }
        break;
    }
}

#[test]
fn extension_handshake_checks_origin_and_path() {
    let check = |origin: &str, path: &str| {
        let req = tokio_tungstenite::tungstenite::http::Request::builder()
            .uri(path)
            .header("origin", origin)
            .body(())
            .unwrap();
        authorize(&req, Response::new(())).is_ok()
    };
    for origin in [
        "chrome-extension://gdnbifehjpmpkhngchhjiiijikgokfdh",
        "chrome-extension://nlgfkakigbblngkkfbjjcnelmnnacbnb",
    ] {
        assert!(check(origin, "/"));
        assert!(check(origin, "/permission-probe"));
        assert!(!check(origin, "/unexpected"));
    }
    assert!(!check("https://example.com", "/"));
    assert!(!check("chrome-extension://other", "/permission-probe"));
}

// Keep tab ownership and observations inside the request. No page content,
// URLs, account names or extension diagnostics are returned to the model.
struct LoginTab(Channel, u64);
async fn request(channel: &Channel, method: &str, params: V) -> Result<V> {
    let (tx, rx) = oneshot::channel();
    let msg = json!({"id":uuid::Uuid::new_v4().to_string(),"method":method,"params":params});
    channel
        .try_send((msg, tx))
        .map_err(|_| anyhow::anyhow!("Browser unavailable"))?;
    let mut frame = tokio::time::timeout(Duration::from_secs(12), rx).await??;
    ensure!(
        frame.get("error").is_none(),
        "Browser did not complete the requested operation"
    );
    Ok(frame["result"].take())
}
impl LoginTab {
    async fn finish(mut self) -> Result<()> {
        request(
            &self.0,
            "tab.release",
            json!({"tabId":self.1,"closeTab":true}),
        )
        .await?;
        self.1 = 0;
        Ok(())
    }
}
impl Drop for LoginTab {
    fn drop(&mut self) {
        if self.1 == 0 {
            return;
        }
        let (sender, id) = (self.0.clone(), self.1);
        tokio::spawn(async move {
            let _ = request(&sender, "tab.release", json!({"tabId":id,"closeTab":true})).await;
        });
    }
}
fn origin(url: &str, site: &str) -> bool {
    reqwest::Url::parse(url).is_ok_and(|u| {
        u.scheme() == "https"
            && u.host_str() == Some(site)
            && u.port_or_known_default() == Some(443)
            && u.username().is_empty()
            && u.password().is_none()
    })
}
fn control<'a>(snapshot: &'a V, labels: &[&str]) -> Option<&'a V> {
    let mut found = snapshot["elements"].as_array()?.iter().filter(|e| {
        matches!(text(e, "role"), "button" | "link")
            && e["disabled"] != true
            && e["offscreen"] != true
            && text(e, "coveredAtCenter").is_empty()
            && labels
                .iter()
                .any(|label| text(e, "name").trim().eq_ignore_ascii_case(label))
    });
    let first = found.next()?;
    found.next().is_none().then_some(first)
}
fn account_controls(page: &V, site: &str) -> bool {
    if control(page, &["sign out", "log out", "退出登录", "登出"]).is_some() {
        return true;
    }
    // Tripo keeps logout inside an unlabeled avatar popover. Its signed-in
    // navigation exposes creator rewards and the personal referral link.
    site == "studio.tripo3d.ai"
        && page["elements"].as_array().is_some_and(|items| {
            let visible = |e: &&V| e["offscreen"] != true;
            items
                .iter()
                .filter(visible)
                .any(|e| e["target"] == "/referral")
                && items
                    .iter()
                    .filter(visible)
                    .any(|e| e["name"] == "Creator level and rewards" || e["name"] == "Upgrade")
        })
}
fn account_matches(page: &V, account: &str) -> bool {
    let matches = |s: &str| {
        s.split(|c: char| !(c.is_ascii_alphanumeric() || ".-_+@".contains(c)))
            .any(|part| part.eq_ignore_ascii_case(account))
    };
    !account.is_empty()
        && (matches(text(page, "text"))
            || page["elements"]
                .as_array()
                .is_some_and(|items| items.iter().any(|e| matches(text(e, "name")))))
}
async fn visit(
    channel: Channel,
    site: &str,
    provider: &str,
    check_only: bool,
    google_account: Option<&str>,
) -> Result<&'static str> {
    let result = request(
        &channel,
        "tabs.create",
        json!({"url":format!("https://{site}/"),"active":false}),
    )
    .await?;
    let id = result["id"].as_u64().context("Missing tab")?;
    let tab = LoginTab(channel, id);
    let mut opened = false;
    let mut selected = false;
    let mut last = "unverified";
    let login = ["sign in", "log in", "登录", "登入"];
    let methods = ["Continue with ", "Sign in with ", "Log in with "]
        .map(|prefix| format!("{prefix}{provider}"));
    for _ in 0..18 {
        tokio::time::sleep(Duration::from_millis(850)).await;
        let meta = request(&tab.0, "tab.attach", json!({"tabId":id})).await?;
        let url = text(&meta, "url");
        if !origin(url, site) {
            return Ok(if origin(url, "accounts.google.com") {
                "google_verification"
            } else {
                "outside_site"
            });
        }
        let page = request(&tab.0, "tab.fastSnapshot", json!({"tabId":id})).await?;
        if !origin(text(&page, "url"), site) {
            return Ok("outside_site");
        }
        if page["readyState"] == "loading" {
            continue;
        }
        if let Some(account) = google_account {
            if account_matches(&page, account) {
                tab.finish().await?;
                return Ok("google_account_matched");
            }
            last = "google_account_unconfirmed";
            continue;
        }
        let entry = control(&page, &login);
        if entry.is_none() && account_controls(&page, site) {
            tab.finish().await?;
            return Ok("account_controls");
        }
        if entry.is_some() {
            last = "signed_out"
        }
        if selected || check_only {
            continue;
        }
        let method = control(&page, &[&methods[0], &methods[1], &methods[2]]);
        let target = if let Some(m) = method {
            selected = true;
            m
        } else if let Some(button) = entry.filter(|_| !opened) {
            opened = true;
            button
        } else {
            continue;
        };
        let expected = json!({"id":target["id"],"role":target["role"],"name":target["name"],"fingerprint":target["fingerprint"]});
        let acted = request(
            &tab.0,
            "tab.fastAct",
            json!({"tabId":id,"action":"click","expected":expected,"pointer":"hide"}),
        )
        .await?;
        if acted["acted"] != true {
            return Ok("unconfirmed_action");
        }
        last = if selected {
            "awaiting_site"
        } else {
            "method_unavailable"
        };
    }
    Ok(last)
}
pub async fn sign_in(site: &str, provider: &str) -> Result<&'static str> {
    let channel = CHANNEL
        .lock()
        .unwrap()
        .clone()
        .filter(|s| !s.is_closed())
        .context("Chrome is not connected to Shun")?;
    let account = fs::read_to_string(home().join("website-google-account")).unwrap_or_default();
    let verify_google = provider.eq_ignore_ascii_case("google") && !account.trim().is_empty();
    if verify_google {
        let identity = visit(
            channel.clone(),
            "myaccount.google.com",
            "",
            true,
            Some(account.trim()),
        )
        .await?;
        if identity != "google_account_matched" {
            return Ok(identity);
        }
    }
    let step = visit(channel.clone(), site, provider, false, None).await?;
    if step != "account_controls" {
        return Ok(step);
    }
    let confirmed = visit(channel, site, provider, true, None).await?;
    Ok(if confirmed == "account_controls" && verify_google {
        "google_and_site_session"
    } else {
        confirmed
    })
}
#[test]
fn login_origin_and_controls() {
    assert!(origin("https://example.com/a", "example.com"));
    for url in [
        "https://example.com.evil.com",
        "https://example.com@evil.com",
        "http://example.com",
        "https://example.com:8080",
    ] {
        assert!(!origin(url, "example.com"));
    }
    let mut p = json!({"elements":[{"role":"button","name":"Sign in"}]});
    assert!(control(&p, &["sign in"]).is_some());
    p["elements"][0]["disabled"] = json!(true);
    assert!(control(&p, &["sign in"]).is_none());
}

#[test]
fn session_evidence_is_scoped() {
    let page = json!({"text":"Example (test@example.org)","elements":[{"target":"/referral"},{"name":"Upgrade"}]});
    assert!(account_matches(&page, "test@example.org"));
    assert!(!account_matches(&page, "est@example.org"));
    assert!(!account_controls(&page, "example.org"));
    assert!(account_controls(&page, "studio.tripo3d.ai"));
}

#[tokio::test]
async fn signed_out_site_uses_saved_method_once_then_closes_owned_tab() {
    let (tx, mut rx) = mpsc::channel::<Call>(8);
    let bridge = tokio::spawn(async move {
        let mut actions = Vec::new();
        while let Some((request, reply)) = rx.recv().await {
            let params = &request["params"];
            let result = match text(&request, "method") {
                "tabs.create" => {
                    assert_eq!(params["active"], false);
                    json!({"id":42})
                }
                "tab.attach" => json!({"url":"https://example.org/"}),
                "tab.fastSnapshot" => {
                    let name = ["Sign in", "Continue with Google", "Log out"][actions.len()];
                    json!({"url":"https://example.org/", "elements":[{"id":1,"role":"button","name":name,"fingerprint":"test"}]})
                }
                "tab.fastAct" => {
                    assert_eq!(params["action"], "click");
                    actions.push(text(&params["expected"], "name").to_owned());
                    json!({"acted":true})
                }
                "tab.release" => {
                    assert_eq!(params["tabId"], 42);
                    assert_eq!(params["closeTab"], true);
                    reply.send(json!({"result":{}})).unwrap();
                    return actions;
                }
                _ => panic!("Unexpected browser operation"),
            };
            reply.send(json!({"result":result})).unwrap();
        }
        panic!("Tab never released")
    });
    assert_eq!(
        visit(tx, "example.org", "Google", false, None)
            .await
            .unwrap(),
        "account_controls"
    );
    assert_eq!(bridge.await.unwrap(), ["Sign in", "Continue with Google"]);
}
