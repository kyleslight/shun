use super::*;
use std::sync::LazyLock;
use tokio::sync::oneshot;

// The personal conversation has one live request. Only a verified public
// account name may cross this boundary, never a credential or arbitrary body.
struct Pending {
    id: String,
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

fn begin() -> Result<(Ticket, oneshot::Receiver<Option<String>>)> {
    let mut slot = PENDING.lock().unwrap();
    ensure!(slot.is_none(), "Another account request is open");
    let id = uuid::Uuid::new_v4().to_string();
    let (reply, rx) = oneshot::channel();
    *slot = Some(Pending {
        id: id.clone(),
        reply,
    });
    Ok((Ticket(id), rx))
}

pub fn pending() -> Option<V> {
    PENDING
        .lock()
        .unwrap()
        .as_ref()
        .map(|p| json!({"id":p.id,"operation":"github_account"}))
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
    let result = match input.get("account") {
        Some(V::Null) => None,
        Some(V::String(value)) => Some(login(value)?),
        _ => bail!("Invalid response"),
    };
    slot.take()
        .unwrap()
        .reply
        .send(result)
        .map_err(|_| anyhow::anyhow!("Request expired"))?;
    Ok(json!({"accepted":true}))
}

pub fn register(tools: &mut Vec<V>) {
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
    let (_ticket, phone) = begin()?;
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
    let (ticket, mut response) = begin().unwrap();
    assert!(begin().is_err());
    let request = pending().unwrap();
    assert!(resolve(&json!({"id":"old","account":null})).is_err());
    assert!(resolve(&json!({"id":request["id"],"account":"invalid\nname"})).is_err());
    let answer = json!({"id":request["id"],"account":"demo-user"});
    resolve(&answer).unwrap();
    assert_eq!(response.try_recv().unwrap().unwrap(), "demo-user");
    assert!(resolve(&answer).is_err());
    let (next, _rx) = begin().unwrap();
    drop(ticket);
    assert!(pending().is_some());
    drop(next);
    assert!(pending().is_none());
}
