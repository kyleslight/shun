use super::*;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as URL64;
use ring::signature::{Ed25519KeyPair, KeyPair};
pub const REGISTRY: &str = "https://api.shunagent.com";
pub fn digest(bytes: &[u8]) -> String {
    ring::digest::digest(&ring::digest::SHA256, bytes)
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
pub fn identity() -> Result<V> {
    store::optional(home().join("publisher.json"), V::Null)
}
fn header(
    identity: &V,
    key: &Ed25519KeyPair,
    method: &str,
    path: &str,
    body: &[u8],
    time: u64,
) -> String {
    let payload = format!("{method}\n{path}\n{time}\n{}", digest(body));
    let sig = URL64.encode(key.sign(payload.as_bytes()).as_ref());
    format!(
        "Shun-Publisher handle={}, device={}, timestamp={time}, signature={sig}",
        text(identity, "handle"),
        text(identity, "deviceId")
    )
}
#[cfg(target_os = "macos")]
const SERVICE: &str = "Shun Publisher";
#[cfg(target_os = "macos")]
pub fn authorization(method: &str, path: &str, body: &[u8]) -> Result<String> {
    let id = identity()?;
    ensure!(
        id.is_object(),
        "Verify your email in Shun’s Publisher settings first."
    );
    let key = security_framework::passwords::get_generic_password(SERVICE, text(&id, "deviceId"))
        .context("Could not access publishing key")?;
    let key =
        Ed25519KeyPair::from_pkcs8(&key).map_err(|_| anyhow::anyhow!("Invalid publishing key"))?;
    Ok(header(&id, &key, method, path, body, now()))
}
#[cfg(not(target_os = "macos"))]
pub fn authorization(_: &str, _: &str, _: &[u8]) -> Result<String> {
    bail!("Publishing key unavailable on this platform")
}
pub async fn request(method: &str, input: &V) -> Result<V> {
    let id = identity()?;
    if method == "publisher.status" {
        return Ok(json!({"identity":id}));
    }
    #[cfg(not(target_os = "macos"))]
    bail!("Publisher registration unavailable on this platform");
    #[cfg(target_os = "macos")]
    {
        use security_framework::passwords::*;
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        let path = home().join("publisher.json");
        let email = text(input, "email").trim();
        match method {
            "publisher.request" => {
                ensure!(id.is_null() && !email.is_empty(), "Enter an email address");
                let res = http
                    .post(format!("{REGISTRY}/v1/publishers/challenge"))
                    .json(&json!({"email":email}))
                    .send()
                    .await?;
                ensure!(
                    res.status().is_success(),
                    "Could not request a verification code"
                );
                let result = res.json::<V>().await?;
                let challenge = text(&result, "challengeId");
                ensure!(!challenge.is_empty(), "Missing verification challenge");
                let pending = json!({"challengeId":challenge,"email":email});
                store::save(home().join("pending-publisher.json"), &pending)?;
                Ok(pending)
            }
            "publisher.verify" => {
                let pending = store::read(home().join("pending-publisher.json"))?;
                ensure!(
                    id.is_null() && input["challengeId"] == pending["challengeId"],
                    "Request a new verification code"
                );
                let secret = Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new())
                    .map_err(|_| anyhow::anyhow!("Key creation failed"))?;
                let key = Ed25519KeyPair::from_pkcs8(secret.as_ref())
                    .map_err(|_| anyhow::anyhow!("Invalid key"))?;
                let res=http.post(format!("{REGISTRY}/v1/publishers/verify")).json(&json!({"challengeId":input["challengeId"],"code":text(input,"code").trim(),"devicePublicKey":URL64.encode(key.public_key().as_ref())})).send().await?;
                ensure!(res.status().is_success(), "Verification failed");
                let v = res.json::<V>().await?;
                let device = text(&v, "deviceId");
                ensure!(
                    !device.is_empty() && !text(&v, "handle").is_empty(),
                    "Incomplete publisher identity"
                );
                set_generic_password(SERVICE, device, secret.as_ref())?;
                let identity = json!({"email":pending["email"],"handle":v["handle"],"domain":v["domain"],"deviceId":device,"boundAt":now()});
                store::save(path, &identity)?;
                let _ = fs::remove_file(home().join("pending-publisher.json"));
                Ok(json!({"identity":identity}))
            }
            "publisher.unbind" => {
                let route = "/v1/publishers/revoke-device";
                let res = http
                    .post(format!("{REGISTRY}{route}"))
                    .header("Authorization", authorization("POST", route, &[])?)
                    .send()
                    .await?;
                ensure!(res.status().is_success(), "Could not revoke this device");
                delete_generic_password(SERVICE, text(&id, "deviceId"))?;
                fs::remove_file(path)?;
                Ok(json!({}))
            }
            _ => bail!("Unknown publisher request"),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn request_signature_covers_exact_body() {
        let key = Ed25519KeyPair::from_seed_unchecked(&[7; 32]).unwrap();
        let h = header(
            &json!({"handle":"fixture","deviceId":"test"}),
            &key,
            "POST",
            "/test",
            b"data",
            123,
        );
        let sig = URL64.decode(h.split("signature=").last().unwrap()).unwrap();
        let public =
            ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, key.public_key());
        for data in ["data", "other"] {
            let payload = format!("POST\n/test\n123\n{}", digest(data.as_bytes()));
            assert_eq!(
                public.verify(payload.as_bytes(), &sig).is_ok(),
                data == "data"
            );
        }
    }
}
