use super::*;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use futures_util::{SinkExt, StreamExt};
use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};
use tokio::task::JoinHandle;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, tungstenite::Message};
mod crypto;
mod download;
mod requests;
mod storage;
use storage::Store;
const RELAY: &str = "wss://relay.shunagent.com";
type Socket = WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>;
fn now() -> i64 {
    jiff::Timestamp::now().as_millisecond()
}
fn uid() -> String {
    uuid::Uuid::new_v4().to_string()
}
fn name() -> String {
    hostname::get()
        .unwrap_or_default()
        .to_string_lossy()
        .trim_end_matches(".local")
        .to_string()
}
async fn dial(path: &str) -> Result<Socket> {
    let url = format!("{RELAY}/v1/{path}");
    let (ws, _) = tokio::time::timeout(
        Duration::from_secs(12),
        tokio_tungstenite::connect_async(url),
    )
    .await??;
    Ok(ws)
}
async fn recv(ws: &mut Socket) -> Result<V> {
    loop {
        let msg = ws.next().await.context("Disconnected")??;
        if msg.is_close() {
            bail!("Disconnected")
        }
        if msg.is_text() || msg.is_binary() {
            ensure!(msg.len() <= 900 * 1024, "Frame too large");
            return Ok(serde_json::from_slice(&msg.into_data())?);
        }
    }
}
const WRITE_TIMEOUT: Duration = Duration::from_secs(10);

// The same task drives reads and heartbeats. A blocked flush must end this
// session so the link supervisor can replace the socket, never reuse it.
async fn write_frame<S>(ws: &mut WebSocketStream<S>, raw: String) -> Result<()>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    tokio::time::timeout(WRITE_TIMEOUT, ws.send(Message::Text(raw.into())))
        .await
        .context("Mobile connection write timed out")??;
    Ok(())
}
async fn send(ws: &mut Socket, v: V) -> Result<()> {
    write_frame(ws, v.to_string()).await
}
struct Link {
    online: Arc<AtomicBool>,
    task: JoinHandle<()>,
}
impl Drop for Link {
    fn drop(&mut self) {
        self.task.abort()
    }
}
struct Group {
    store: Store,
    host: bool,
    jobs: HashMap<String, Link>,
}
type Shared = Arc<Mutex<Group>>;
fn attach(group: &Shared, link: V) {
    let weak = Arc::downgrade(group);
    let ch = text(&link, "channelId").to_string();
    let online = Arc::new(AtomicBool::new(false));
    let flag = online.clone();
    let mut g = group.lock().unwrap();
    let host = g.host;
    let task = tokio::spawn(async move {
        let mut link = link;
        let mut attempt = 0;
        let mut seq = link["sendSequence"].as_u64().unwrap_or_default();
        let mut req = requests::Requests::default();
        loop {
            let started = std::time::Instant::now();
            let _ = session(&weak, &mut link, host, &flag, &mut seq, &mut req).await;
            flag.store(false, Ordering::Relaxed);
            if weak.strong_count() == 0 {
                break;
            }
            if started.elapsed().as_secs() > 30 {
                attempt = 0
            }
            tokio::time::sleep(Duration::from_secs(1 << attempt)).await;
            attempt = (attempt + 1).min(5);
        }
    });
    g.jobs.insert(ch, Link { online, task });
}
type Weak = std::sync::Weak<Mutex<Group>>;
fn persist(group: &Weak, l: &V) -> Result<()> {
    let group = group.upgrade().context("Closed")?;
    let mut g = group.lock().unwrap();
    ensure!(
        rows(&g.store.state["links"]).any(|item| item["channelId"] == l["channelId"]),
        "Unpaired"
    );
    g.store.update(l, false)
}
async fn session(
    group: &Weak,
    l: &mut V,
    host: bool,
    flag: &AtomicBool,
    seq: &mut u64,
    req: &mut requests::Requests,
) -> Result<()> {
    let ch = text(l, "channelId");
    ensure!(safe(ch) && ch.len() >= 24, "Invalid link");
    let role = if host { "desktop&presence=1" } else { "mobile" };
    let mut ws = dial(&format!("link/{ch}?role={role}")).await?;
    flag.store(true, Ordering::Relaxed);
    req.offline();
    let mut peer = true;
    let mut heartbeat = tokio::time::interval(Duration::from_secs(15));
    let mut tick = tokio::time::interval(Duration::from_millis(500));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut last = std::time::Instant::now();
    loop {
        let frames = tokio::select! {
            _ = heartbeat.tick() => {
                ensure!(last.elapsed().as_secs()<46,"Connection lost");
                send(&mut ws,json!({"type":"relay.ping","sequence":now()})).await?;
                continue
            }
            _ = tick.tick(), if host => req.push(peer).await?,
            frame = recv(&mut ws) => {
                let frame=frame?;
                last=std::time::Instant::now();
                if frame["type"]=="relay.presence" {
                    peer=frame["online"]==true;
                    if !peer { req.offline(); }
                    continue
                }
                let Ok((n,p))=crypto::decode(l,&frame,host) else { continue };
                let mut next=l.clone();
                next["receiveSequence"]=json!(n);
                persist(group,&next)?;
                *l=next;
                if !host || !p["id"].is_string() || !p["kind"].is_string() { continue }
                vec![req.reply(&p).await]
            }
        };
        for p in frames {
            let n = *seq + 1;
            if n > l["sendSequence"].as_u64().unwrap_or_default() {
                let mut v = l.clone();
                v["sendSequence"] = json!(n + 255);
                persist(group, &v)?;
                *l = v;
            }
            *seq = n;
            let mut raw = crypto::encode(l, p.clone(), n, host)?;
            if raw.len() > 900 * 1024 {
                let smaller = if let Some(e) = p.get("event") {
                    json!({"kind":"push","event":{"taskId":e["taskId"],"seq":e["seq"],"timestamp":e["timestamp"],"type":"invalidate","payload":{}}})
                } else {
                    json!({"id":p["id"],"kind":p["kind"],"payload":{"ok":false,"error":{"code":"TOO_LARGE","message":"Response too large."}}})
                };
                raw = crypto::encode(l, smaller, n, host)?;
            }
            write_frame(&mut ws, raw).await?;
        }
    }
}
fn load(host: bool) -> Result<Shared> {
    let store = Store::load(host)?;
    let list = store.state["links"].clone();
    let g = Arc::new(Mutex::new(Group {
        store,
        host,
        jobs: HashMap::new(),
    }));
    for l in rows(&list) {
        attach(&g, l.clone())
    }
    Ok(g)
}
fn add(g: &Shared, link: V) -> Result<()> {
    {
        let mut group = g.lock().unwrap();
        group.store.update(&link, false)?;
        let links = group.store.state["links"].clone();
        group
            .jobs
            .retain(|k, _| rows(&links).any(|l| l["channelId"] == *k));
    }
    attach(g, link);
    Ok(())
}
fn list(g: &Shared) -> V {
    let g = g.lock().unwrap();
    V::Array(rows(&g.store.state["links"]).map(|l|{
 let online=g.jobs.get(text(l,"channelId")).is_some_and(|j|j.online.load(Ordering::Relaxed));
 json!({"id":l["id"],"name":l["name"],"connected":online,"pairedAt":if g.host{&l["createdAt"]}else{&l["pairedAt"]}})
 }).collect())
}
async fn pair(mut ws: Socket, g: Shared, id: String, key: V, identity: String) -> Result<()> {
    let mut secret = None;
    let channel = crypto::token::<24>()?;
    let token = crypto::token::<32>()?;
    let mut complete = false;
    loop {
        let frame = recv(&mut ws).await?;
        match text(&frame, "type") {
            "pairing.request" if frame["protocolVersion"] == 1 && secret.is_none() => {
                let (raw, info) =
                    crypto::shared(&key, text(&frame, "mobileEphemeralPublicKey"), &id)?;
                let mut grant = crypto::seal(
                    &raw,
                    &info,
                    &json!({"type":"pairing.grant","protocolVersion":1,"desktopId":identity,"desktopName":name(),"desktopIdentityPublicKey":identity,"linkChannelId":channel,"linkKey":token,"issuedAt":now()}),
                )?;
                grant["type"] = json!("pairing.grant");
                send(&mut ws, grant).await?;
                secret = Some((raw, info));
            }
            "pairing.ack" if !complete => {
                let (raw, info) = secret.as_ref().context("Unexpected ack")?;
                let a = crypto::open(raw, info, &frame)?;
                ensure!(
                    a["desktopId"] == identity
                        && a["type"] == "pairing.ack"
                        && a["mobileIdentityPublicKey"].is_string(),
                    "Invalid acknowledgment"
                );
                add(
                    &g,
                    json!({"id":uid(),"channelId":channel,"key":token,"mobileIdentityPublicKey":a["mobileIdentityPublicKey"],"name":text(&a,"mobileName").chars().take(120).collect::<String>(),"createdAt":now(),"sendSequence":0,"receiveSequence":0}),
                )?;
                complete = true;
                send(&mut ws, json!({"type":"pairing.complete"})).await?;
            }
            "pairing.saved" => break,
            _ => {}
        }
    }
    Ok(())
}
async fn connect(g: &Shared, s: &str) -> Result<()> {
    ensure!(s.len() < 8192, "Invalid code");
    let v: V = serde_json::from_str(s)?;
    let ch = text(&v, "channelId");
    ensure!(
        v["version"] == 1
            && v["relay"] == RELAY
            && safe(ch)
            && ch.len() >= 24
            && v["expiresAt"].as_i64().unwrap_or_default() > now(),
        "Invalid code"
    );
    let identity = g.lock().unwrap().store.identity()?;
    let key = crypto::keypair()?;
    let (raw, info) = crypto::shared(&key, text(&v, "desktopEphemeralPublicKey"), ch)?;
    let mut ws = dial(&format!("pair/{ch}?role=mobile")).await?;
    send(&mut ws,json!({"type":"pairing.request","protocolVersion":1,"mobileEphemeralPublicKey":key["publicKey"]})).await?;
    let grant = crypto::open(&raw, &info, &recv(&mut ws).await?)?;
    ensure!(
        grant["type"] == "pairing.grant"
            && grant["protocolVersion"] == 1
            && grant["desktopId"].is_string()
            && grant["desktopIdentityPublicKey"] == v["desktopIdentityPublicKey"]
            && grant["desktopId"] == v["desktopIdentityPublicKey"]
            && safe(text(&grant, "linkChannelId"))
            && B64.decode(text(&grant, "linkKey"))?.len() == 32,
        "Invalid grant"
    );
    let mut ack = crypto::seal(
        &raw,
        &info,
        &json!({"type":"pairing.ack","desktopId":grant["desktopId"],"mobileIdentityPublicKey":identity,"mobileName":name(),"receivedAt":now()}),
    )?;
    ack["type"] = json!("pairing.ack");
    send(&mut ws, ack).await?;
    ensure!(
        recv(&mut ws).await?["type"] == "pairing.complete",
        "Pairing incomplete"
    );
    add(
        g,
        json!({"id":grant["desktopId"],"name":grant["desktopName"],"relay":RELAY,"channelId":grant["linkChannelId"],"key":grant["linkKey"],"pairedAt":now(),"sendSequence":0,"receiveSequence":0}),
    )?;
    send(&mut ws, json!({"type":"pairing.saved"})).await
}
#[derive(Default)]
pub struct Devices {
    host: Option<Shared>,
    client: Option<Shared>,
    pairing: Option<JoinHandle<()>>,
}
impl Devices {
    pub fn start(&mut self) {
        self.host = load(true).ok();
        self.client = load(false).ok();
    }
    pub async fn request(&mut self, q: &V) -> Result<V> {
        if self.host.is_none() {
            self.host = Some(load(true)?)
        }
        if self.client.is_none() {
            self.client = Some(load(false)?)
        }
        let host = self.host.as_ref().unwrap();
        let client = self.client.as_ref().unwrap();
        match text(q, "op") {
            "pair" => {
                if let Some(job) = self.pairing.take() {
                    job.abort()
                }
                let identity = host.lock().unwrap().store.identity()?;
                let key = crypto::keypair()?;
                let ch = crypto::token::<24>()?;
                let ws = dial(&format!("pair/{ch}?role=desktop&ttl=300")).await?;
                let expires = now() + 300000;
                let code=json!({"version":1,"relay":RELAY,"channelId":ch,"desktopEphemeralPublicKey":key["publicKey"],"desktopIdentityPublicKey":identity,"expiresAt":expires}).to_string();
                let svg = qrcode::QrCode::new(code.as_bytes())?
                    .render::<qrcode::render::svg::Color>()
                    .build();
                let group = host.clone();
                self.pairing = Some(tokio::spawn(async move {
                    let _ = tokio::time::timeout(
                        Duration::from_secs(300),
                        pair(ws, group, ch, key, identity),
                    )
                    .await;
                }));
                return Ok(json!({"qr":code,"expiresAt":expires,"svg":svg}));
            }
            "connect" => {
                tokio::time::timeout(Duration::from_secs(30), connect(client, text(q, "text")))
                    .await??
            }
            "forget" | "disconnect" => {
                let mut g = if q["op"] == "forget" { host } else { client }
                    .lock()
                    .unwrap();
                let l = rows(&g.store.state["links"])
                    .find(|l| l["id"] == q["target"])
                    .context("Missing device")?
                    .clone();
                g.store.update(&l, true)?;
                g.jobs.remove(text(&l, "channelId"));
            }
            _ => {}
        }
        Ok(json!({"phones":list(host),"computers":list(client)}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio_tungstenite::tungstenite::protocol::Role;

    #[tokio::test]
    async fn stalled_peer_releases_session_and_a_fresh_link_can_write() {
        let (stream, _unread) = tokio::io::duplex(64);
        let mut stalled = WebSocketStream::from_raw_socket(stream, Role::Client, None).await;
        let failure = tokio::time::timeout(
            WRITE_TIMEOUT + Duration::from_secs(2),
            write_frame(&mut stalled, "x".repeat(4096)),
        )
        .await
        .expect("stalled write held the session open")
        .unwrap_err();
        assert!(failure.is::<tokio::time::error::Elapsed>());
        drop(stalled);

        let (stream, peer) = tokio::io::duplex(64);
        let mut fresh = WebSocketStream::from_raw_socket(stream, Role::Client, None).await;
        let mut receiver = WebSocketStream::from_raw_socket(peer, Role::Server, None).await;
        write_frame(&mut fresh, "ready".into()).await.unwrap();
        assert_eq!(receiver.next().await.unwrap().unwrap(), Message::text("ready"));
    }
}
