use super::*;
use std::sync::LazyLock;
use tokio::sync::oneshot;

// Challenges are short-lived. Web answers stay sealed until the signed helper.
struct Pending {
    id: String,
    challenge: Option<V>,
    reply: oneshot::Sender<Option<String>>,
}

static PENDING: LazyLock<Mutex<Option<Pending>>> = LazyLock::new(|| Mutex::new(None));

struct Ticket(String);
impl Drop for Ticket {
    fn drop(&mut self) {
        let mut slot = PENDING.lock().unwrap();
        if slot.as_ref().is_some_and(|p| p.id == self.0) {
            *slot = None;
        }
    }
}

fn begin(challenge: Option<V>) -> Result<(Ticket, oneshot::Receiver<Option<String>>)> {
    let mut slot = PENDING.lock().unwrap();
    ensure!(slot.is_none(), "Another account request is open");
    let id = uuid::Uuid::new_v4().to_string();
    let (reply, rx) = oneshot::channel();
    *slot = Some(Pending {
        id: id.clone(),
        challenge,
        reply,
    });
    Ok((Ticket(id), rx))
}

pub fn pending() -> Option<V> {
    PENDING
        .lock()
        .unwrap()
        .as_ref()
        .map(|p| match &p.challenge {
            Some(info) => json!({"id":p.id,"operation":"web","challenge":info}),
            None => json!({"id":p.id,"operation":"github_account"}),
        })
}

fn login(value: &str) -> Result<String> {
    ensure!(
        (1..=39).contains(&value.len())
            && value
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
            && !value.starts_with('-')
            && !value.ends_with('-')
            && !value.contains("--"),
        "Invalid account"
    );
    Ok(value.to_owned())
}

pub fn resolve(input: &V) -> Result<V> {
    let mut slot = PENDING.lock().unwrap();
    ensure!(
        slot.as_ref().is_some_and(|p| p.id == text(input, "id")),
        "Request expired"
    );
    let result = if slot.as_ref().unwrap().challenge.is_some() {
        match input.get("sealed") {
            Some(V::Null) => None,
            Some(V::String(v))
                if (80..=8192).contains(&v.len())
                    && v.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')) =>
            {
                Some(v.clone())
            }
            _ => bail!("Invalid sealed response"),
        }
    } else {
        match input.get("account") {
            Some(V::Null) => None,
            Some(V::String(value)) => Some(login(value)?),
            _ => bail!("Invalid response"),
        }
    };
    slot.take()
        .unwrap()
        .reply
        .send(result)
        .map_err(|_| anyhow::anyhow!("Request expired"))?;
    Ok(json!({"accepted":true}))
}

pub fn register_web(tools: &mut Vec<V>) {
    #[cfg(target_os = "macos")]
    tools.push(json!({"type":"function","function":{
        "name":"vault_website",
        "description":"Use Vault for requested federated sign-in in the configured browser session. Use only the destination hostname, never a login or callback URL. Omit provider to reuse the saved method unless the user specifies one. Launch is not proof of sign-in. Vault attempts the login controls itself. Do not open additional windows, repeat the attempt, or direct the user to a Mac. Report only confirmed progress. Never request credentials in chat.",
        "parameters":{"type":"object","properties":{"site":{"type":"string","maxLength":253},"provider":{"enum":["Google","Apple","Microsoft","GitHub"],"type":"string"}},"required":["site"],"additionalProperties":false}
    }}));
    #[cfg(not(target_os = "macos"))]
    let _ = tools;
    #[cfg(target_os="macos")]
    tools.push(json!({"type":"function","function":{
        "name":"vault_app_store_connect",
        "description":"Use Vault on Mac or a paired phone for Apple sign-in or creating an App Store Connect iOS app record. For an explicitly requested new record, provide the exact approved app name, registered bundle ID, SKU and primary language. Keep this operation here even when delegating the build. Never request credentials or codes in chat. Wait for the result. Do not retry a cancellation.",
        "parameters":{"type":"object","properties":{"action":{"type":"string","enum":["sign_in","create_app"]},"name":{"type":"string"},"bundleId":{"type":"string"},"sku":{"type":"string"},"language":{"type":"string"}},"required":["action"],"additionalProperties":false}
    }}));
}

pub fn register(tools: &mut Vec<V>) {
    register_web(tools);
    tools.push(json!({"type":"function","function":{
        "name":"vault_github_account",
        "description":"Ask Shun Vault which GitHub account a saved or one-time token belongs to. Returns only the username, never the token. Use only for a requested GitHub account check. Never request secrets in chat. Do not retry a declined request.",
        "parameters":{"type":"object","properties":{},"additionalProperties":false,"required":[]}
    }}));
}

async fn desktop() -> Result<Option<String>> {
    let path = env::current_exe()?.with_file_name("ShunVault");
    if !path.is_file() {
        return std::future::pending().await;
    }
    let result = tokio::process::Command::new(path)
        .arg("github-account")
        .env_clear()
        .kill_on_drop(true)
        .output()
        .await?;
    ensure!(result.status.success(), "Vault unavailable");
    let name = std::str::from_utf8(&result.stdout)?.trim();
    if name.is_empty() {
        return Ok(None);
    }
    Ok(Some(login(name)?))
}

pub async fn execute() -> Result<String> {
    let (_ticket, phone) = begin(None)?;
    let account = tokio::select! {
        biased;
        answer = phone => answer?,
        answer = desktop() => answer?,
        _ = tokio::time::sleep(Duration::from_secs(120)) => bail!("Account request expired"),
    };
    match account {
        Some(name) => Ok(json!({"githubLogin":name}).to_string()),
        None => bail!("Account request cancelled"),
    }
}

#[test]
fn account_requests_are_one_use_and_cancel_with_the_owner() {
    let (ticket, mut response) = begin(None).unwrap();
    assert!(begin(None).is_err());
    let request = pending().unwrap();
    assert!(resolve(&json!({"id":"old","account":null})).is_err());
    assert!(resolve(&json!({"id":request["id"],"account":"invalid\nname"})).is_err());
    let answer = json!({"id":request["id"],"account":"demo-user"});
    resolve(&answer).unwrap();
    assert_eq!(response.try_recv().unwrap().unwrap(), "demo-user");
    assert!(resolve(&answer).is_err());
    let (next, _rx) = begin(None).unwrap();
    drop(ticket);
    assert!(pending().is_some());
    drop(next);
    assert!(pending().is_none());
    let (_ticket, mut rx) = begin(Some(json!({"kind":"code"}))).unwrap();
    let id = pending().unwrap()["id"].clone();
    assert!(resolve(&json!({"id":id,"account":"123456"})).is_err());
    assert!(resolve(&json!({"id":id,"sealed":"123456"})).is_err());
    let sealed = json!({"id":id,"sealed":"a".repeat(100)});
    resolve(&sealed).unwrap();
    assert!(resolve(&sealed).is_err());
    assert!(rx.try_recv().unwrap().is_some());
}

type Status = (&'static str, std::time::Instant);
static STATUS: Mutex<Option<Status>> = Mutex::new(None);

fn set_status(state: &'static str) {
    *STATUS.lock().unwrap() = Some((state, std::time::Instant::now()));
}

pub fn status() -> Option<&'static str> {
    let (state, at) = (*STATUS.lock().unwrap())?;
    let ttl = match state {
        "signed_in" | "created" | "failed" | "cancelled" | "expired" | "website_confirmed" | "website_attention" | "website_cancelled" => 12,
        _ => 900,
    };
    (at.elapsed().as_secs() < ttl).then_some(state)
}

struct SessionStatus;
impl Drop for SessionStatus {
    fn drop(&mut self) {
        if !matches!(
            status(),
            Some("signed_in" | "created" | "cancelled" | "expired" | "website_cancelled" | "website_attention" | "website_confirmed")
        ) {
            set_status("failed");
        }
    }
}

static ACTIVE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub async fn app_store_connect(args: &V) -> Result<String> {
    use std::process::Stdio;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let creating = text(args, "action") == "create_app";
    if creating {
        for field in ["name", "bundleId", "sku", "language"] {
            let v = text(args, field);
            ensure!(
                !v.trim().is_empty() && v.len() <= 255 && !v.chars().any(char::is_control),
                "Missing or invalid {field}"
            );
        }
    }
    let _session = ACTIVE.try_lock().context("Another Vault session is open")?;
    let mut child = tokio::process::Command::new(env::current_exe()?.with_file_name("ShunVault"))
        .arg("app-store-connect")
        .env_clear()
        .kill_on_drop(true)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut input = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap()).lines();
    input.write_all(format!("{args}\n").as_bytes()).await?;
    set_status("opening");
    let _cleanup = SessionStatus;
    let deadline = tokio::time::sleep(Duration::from_secs(900));
    tokio::pin!(deadline);
    let mut pending: Option<(Ticket, oneshot::Receiver<Option<String>>)> = None;
    let mut login_asked = false;
    loop {
        let line = tokio::select! {
            _ = &mut deadline => {
                set_status("expired");
                bail!("Sign-in expired without confirmation. Do not retry.")
            }
            line = output.next_line() => line?.context("Vault session ended without confirmation")?,
            reply = async { (&mut pending.as_mut().unwrap().1).await }, if pending.is_some() => {
                pending = None;
                let Some(answer) = reply? else {
                    set_status("cancelled");
                    bail!("Vault request cancelled. Do not retry.")
                };
                set_status("verifying");
                input.write_all(format!("{answer}\n").as_bytes()).await?;
                continue
            }
        };
        let info: V = serde_json::from_str(&line)?;
        match text(&info, "kind") {
            "signed_in" if !creating => {
                set_status("signed_in");
                return Ok("App Store Connect sign-in verified. No app was created.".to_owned());
            }
            "created" if creating => {
                let id = text(&info, "appId");
                ensure!(
                    !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()),
                    "Cannot verify app record"
                );
                set_status("created");
                return Ok(format!(
                    "App created: https://appstoreconnect.apple.com/apps/{id}"
                ));
            }
            "manual" => {
                if pending.take().is_some() {
                    input.write_all(b"withdraw\n").await?;
                }
                set_status("manual")
            }
            "cancelled" => {
                set_status("cancelled");
                bail!("Sign-in cancelled. Do not retry.")
            }
            "stalled" => set_status("stalled"),
            "verifying" => set_status("verifying"),
            "creating" => set_status("creating"),
            "login" | "code" | "approve" | "page" => {
                ensure!(pending.is_none(), "A Vault request is already pending");
                if info["kind"] == "login" {
                    ensure!(
                        !login_asked,
                        "Sign-in did not advance. Do not request the password again."
                    );
                    login_asked = true;
                }
                set_status("waiting");
                pending = Some(begin(Some(info))?);
            }
            _ => bail!(
                "App Store Connect could not confirm the operation. Do not retry automatically."
            ),
        }
    }
}

pub async fn website(args: &V) -> Result<String> {
    use std::process::Stdio;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let _guard = ACTIVE.try_lock().context("Another Vault session is open")?;
    let _cleanup = SessionStatus;
    set_status("website");
    let mut child = tokio::process::Command::new(env::current_exe()?.with_file_name("ShunVault"))
        .arg("website")
        .env_clear()
        // Closing stdin cancels the helper, which must outlive the caller
        // briefly to shut down its dedicated browser and flush the profile.
        .kill_on_drop(false)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut input = child.stdin.take().unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut request = json!({"site":text(args,"site")});
    if let Some(provider) = args.get("provider") { request["provider"]=provider.clone() }
    let current=fs::read_to_string(home().join("website-session")).is_ok_and(|s|s.trim()=="current");
    if current {request["session"]=json!("current")}
    input.write_all(format!("{request}\n").as_bytes()).await?;
    let mut pending: Option<(Ticket, oneshot::Receiver<Option<String>>)> = None;
    let deadline = tokio::time::sleep(Duration::from_secs(300));
    tokio::pin!(deadline);
    let mut asked = false;
    loop {
        let line = tokio::select! {
            _ = &mut deadline => bail!("Website sign-in timed out. Do not retry."),
            line = lines.next_line() => line?.context("Website sign-in unavailable")?,
            reply = async { (&mut pending.as_mut().unwrap().1).await }, if pending.is_some() => {
                pending = None;
                let Some(sealed) = reply? else { set_status("website_cancelled"); bail!("Cancelled. Do not retry.") };
                input.write_all(format!("{sealed}\n").as_bytes()).await?;
                continue
            }
        };
        let info: V = serde_json::from_str(&line)?;
        match text(&info, "kind") {
            "website" if !asked => {
                asked = true;
                pending = Some(begin(Some(info))?);
                continue
            }
            "opened" => {
                set_status("website_received");
                if pending.take().is_some() {
                    input.write_all(b"withdraw\n").await?;
                }
                continue
            }
            _ => {}
        }
        set_status(match text(&info,"result") {
            "cancelled" => "website_cancelled",
            _ => "website_attention",
        });
        match text(&info,"result") {
            "choose_provider" => return Ok("No saved method. Ask which sign-in provider to use.".into()),
            "cancelled" => bail!("Cancelled. Do not retry."),
            "current" if current => {
                drop(pending);
                set_status("website_received");
                let step = browser::sign_in(text(&info,"site"), text(&info,"provider"))
                    .await.unwrap_or("unconfirmed");
                let confirmed = matches!(step, "google_returned" | "account_controls");
                set_status(if confirmed { "website_confirmed" } else { "website_attention" });
                let detail = match step {
                    "google_returned" => "Signed back in through Google with the selected account. The site confirmed sign-in.",
                    "account_controls" => "The website shows signed-in controls. The account identity was not verified.",
                    "method_unavailable" | "account_button_unconfirmed" => "The saved sign-in method is still remembered. The matching button could not be confirmed on this page.",
                    "google_verification" | "google_account_unconfirmed" => "The selected Google account could not be confirmed.",
                    "awaiting_google" | "awaiting_site" => "Sign-in started, but the website has not yet confirmed it.",
                    _ => "Website sign-in could not be confirmed.",
                };
                return Ok(format!("{detail} Report the outcome briefly in the user's language. Do not speculate about causes, ask for credentials or manual desktop actions, retry, or open another window."));
            }
            "launched" => return Ok(format!("Chrome launched for {}. Preferred sign-in method: {}. Step: {}. Sign-in is unverified. Never ask for secrets in chat or retry a sign-in that has started.",text(&info,"site"),text(&info,"provider"),text(&info,"step"))),
            _ => bail!("Website sign-in unavailable"),
        }
    }
}
