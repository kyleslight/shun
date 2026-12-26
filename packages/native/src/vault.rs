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
    #[cfg(not(target_os = "macos"))]
    let _ = tools;
    #[cfg(target_os="macos")]
    tools.push(json!({"type":"function","function":{
        "name":"vault_app_store_connect",
        "description":"Use the paired phone for Apple sign-in or creating an App Store Connect iOS app record. For an explicitly requested new record, provide the exact approved app name, registered bundle ID, SKU and primary language. Keep this operation here even when delegating the build. Never request credentials or codes in chat. Wait for the result. Do not retry a cancellation.",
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
    static ACTIVE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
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
    tokio::time::timeout(Duration::from_secs(900),async {
        loop {
            let line=output.next_line().await?.context("Vault session ended")?;
            let info:V=serde_json::from_str(&line)?;
            match text(&info,"kind") {
                "signed_in" if !creating => return Ok("Signed in to App Store Connect in Vault.".to_owned()),
                "created" if creating => {
                    let id=text(&info,"appId");
                    ensure!(!id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()),"Cannot verify app record");
                    return Ok(format!("App created: https://appstoreconnect.apple.com/apps/{id}"))
                }
                "login"|"code"|"approve"|"page" => {
                    let (_ticket,rx)=begin(Some(info))?;
                    let answer=rx.await?.context("Vault request cancelled. Do not retry.")?;
                    input.write_all(format!("{answer}\n").as_bytes()).await?;
                }
                _=>bail!("App Store Connect could not confirm the operation. Check the app list before retrying."),
            }
        }
    }).await.context("Vault session expired")?
}
