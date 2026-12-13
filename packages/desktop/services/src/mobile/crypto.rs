use super::*;
use ring::{
    aead, hkdf,
    rand::{SecureRandom, SystemRandom},
};
use x25519_dalek::{PublicKey, StaticSecret};
fn random<const N: usize>() -> Result<[u8; N]> {
    let mut b = [0; N];
    SystemRandom::new()
        .fill(&mut b)
        .map_err(|_| anyhow::anyhow!("Random source unavailable"))?;
    Ok(b)
}
pub fn token<const N: usize>() -> Result<String> {
    Ok(B64.encode(random::<N>()?))
}
pub fn keypair() -> Result<V> {
    let raw = random::<32>()?;
    let key = StaticSecret::from(raw);
    let pk = PublicKey::from(&key);
    let mut bytes = vec![48, 42, 48, 5, 6, 3, 43, 101, 110, 3, 33, 0];
    bytes.extend(pk.as_bytes());
    let mut sk = vec![48, 46, 2, 1, 0, 48, 5, 6, 3, 43, 101, 110, 4, 34, 4, 32];
    sk.extend(raw);
    Ok(json!({"publicKey":B64.encode(bytes),"privateKey":B64.encode(sk)}))
}
fn derive(secret: &[u8], info: &str) -> Result<[u8; 32]> {
    let key = hkdf::Salt::new(hkdf::HKDF_SHA256, &[]).extract(secret);
    let mut bytes = [0; 32];
    key.expand(&[info.as_bytes()], hkdf::HKDF_SHA256)
        .and_then(|v| v.fill(&mut bytes))
        .map_err(|_| anyhow::anyhow!("Key derivation failed"))?;
    Ok(bytes)
}
pub fn shared(pair: &V, peer: &str, id: &str) -> Result<([u8; 32], String)> {
    let pk = B64.decode(peer)?;
    let sk = B64.decode(text(pair, "privateKey"))?;
    ensure!(
        pk.len() == 44
            && pk.starts_with(&[48, 42, 48, 5, 6, 3, 43, 101, 110, 3, 33, 0])
            && sk.len() == 48
            && safe(id),
        "Invalid key"
    );
    let secret = StaticSecret::from(<[u8; 32]>::try_from(&sk[16..])?)
        .diffie_hellman(&PublicKey::from(<[u8; 32]>::try_from(&pk[12..])?));
    ensure!(secret.was_contributory(), "Invalid peer");
    let info = format!(r#"{{"protocol":"shun-pair-v1","channelId":"{id}"}}"#);
    Ok((derive(secret.as_bytes(), &info)?, info))
}
fn key(raw: &[u8]) -> Result<aead::LessSafeKey> {
    Ok(aead::LessSafeKey::new(
        aead::UnboundKey::new(&aead::AES_256_GCM, raw)
            .map_err(|_| anyhow::anyhow!("Invalid key"))?,
    ))
}
pub fn seal(raw: &[u8], aad: &str, v: &V) -> Result<V> {
    let n = random::<12>()?;
    let mut b = serde_json::to_vec(v)?;
    key(raw)?
        .seal_in_place_append_tag(
            aead::Nonce::assume_unique_for_key(n),
            aead::Aad::from(aad.as_bytes()),
            &mut b,
        )
        .map_err(|_| anyhow::anyhow!("Cannot seal message"))?;
    Ok(json!({"nonce":B64.encode(n),"ciphertext":B64.encode(b)}))
}
pub fn open(raw: &[u8], aad: &str, v: &V) -> Result<V> {
    let n = B64.decode(text(v, "nonce"))?;
    let mut b = B64.decode(text(v, "ciphertext"))?;
    let p = key(raw)?
        .open_in_place(
            aead::Nonce::assume_unique_for_key(n.try_into().ok().context("Invalid nonce")?),
            aead::Aad::from(aad.as_bytes()),
            &mut b,
        )
        .map_err(|_| anyhow::anyhow!("Invalid message"))?;
    Ok(serde_json::from_slice(p)?)
}
pub fn direction(link: &V, to_phone: bool) -> Result<[u8; 32]> {
    let raw = B64.decode(text(link, "key"))?;
    ensure!(raw.len() == 32, "Invalid link");
    derive(
        &raw,
        if to_phone {
            "shun-link-v1|desktop-to-mobile"
        } else {
            "shun-link-v1|mobile-to-desktop"
        },
    )
}
pub fn encode(link: &V, payload: V, seq: u64, host: bool) -> Result<String> {
    let id = text(link, "channelId");
    let msg = uid();
    let env = json!({"version":1,"messageId":msg,"type":"rpc","createdAt":now(),"payload":payload});
    let mut v = seal(
        &direction(link, host)?,
        &format!("v1|{id}|{msg}|{seq}"),
        &env,
    )?;
    v["version"] = json!(1);
    v["linkId"] = json!(id);
    v["messageId"] = json!(msg);
    v["sequence"] = json!(seq);
    Ok(v.to_string())
}
pub fn decode(link: &V, v: &V, host: bool) -> Result<(u64, V)> {
    let id = text(link, "channelId");
    let msg = text(v, "messageId");
    let n = v["sequence"].as_u64().context("Missing sequence")?;
    ensure!(
        n > link["receiveSequence"].as_u64().unwrap_or(0)
            && n <= 9007199254740991
            && v["version"] == 1
            && v["linkId"] == id,
        "Unexpected message"
    );
    let mut e = open(&direction(link, !host)?, &format!("v1|{id}|{msg}|{n}"), v)?;
    ensure!(
        e["messageId"] == msg && e["type"] == "rpc" && e["version"] == 1,
        "Unexpected envelope"
    );
    Ok((n, e["payload"].take()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pairing_and_bidirectional_rpc() -> Result<()> {
        let (a, b) = (keypair()?, keypair()?);
        let id = "test-channel";
        let (raw, aad) = shared(&a, text(&b, "publicKey"), id)?;
        assert_eq!(shared(&b, text(&a, "publicKey"), id)?, (raw, aad));
        let mut link = json!({"key":B64.encode(raw),"channelId":id});
        for host in [false, true] {
            let payload = json!({"text":"你好","method":"task.open"});
            let mut frame: V = serde_json::from_str(&encode(&link, payload.clone(), 42, host)?)?;
            link["receiveSequence"] = json!(41);
            assert_eq!(decode(&link, &frame, !host)?, (42, payload));
            assert!(decode(&link, &frame, host).is_err());
            link["receiveSequence"] = json!(42);
            assert!(decode(&link, &frame, !host).is_err());
            frame["sequence"] = json!(43);
            assert!(decode(&link, &frame, !host).is_err());
        }
        Ok(())
    }
}
