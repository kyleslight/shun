use super::*;
use http_body_util::Full;
use hyper::{
    Request, Response,
    body::{Bytes, Incoming},
    server::conn::http1,
    service::service_fn,
};
use hyper_util::rt::TokioIo;
use std::convert::Infallible;

pub struct Host {
    pub origin: String,
    root: PathBuf,
    token: String,
    server: tokio::task::JoinHandle<()>,
}
impl Drop for Host {
    fn drop(&mut self) {
        self.server.abort()
    }
}
fn asset(root: &Path, raw: &str) -> Option<PathBuf> {
    let path = percent_encoding::percent_decode_str(raw)
        .decode_utf8()
        .ok()?;
    if path.split('/').any(|p| p.starts_with('.')) {
        return None;
    }
    let file = root.join(path.as_ref()).canonicalize().ok()?;
    (file.starts_with(root) && file.is_file() && file.metadata().ok()?.len() <= 32 * 1024 * 1024)
        .then_some(file)
}
impl Host {
    pub fn serve(slot: &mut HashMap<String, Host>, id: &str, file: &Path) -> Result<String> {
        let root = file.parent().context("Missing directory")?;
        if !slot
            .get(id)
            .is_some_and(|h| h.root == root && !h.server.is_finished())
        {
            let listener = std::net::TcpListener::bind(("127.0.0.1", 0))?;
            listener.set_nonblocking(true)?;
            let address = listener.local_addr()?.to_string();
            let listener = tokio::net::TcpListener::from_std(listener)?;
            let token = uid();
            let origin = format!("http://{address}");
            let dir = root.to_owned();
            let prefix = format!("/{token}/");
            let server = tokio::spawn(async move {
                let mut connections = tokio::task::JoinSet::new();
                loop {
                    let Ok(Ok((stream, _))) =
                        tokio::time::timeout(Duration::from_secs(3600), listener.accept()).await
                    else {
                        break;
                    };
                    while connections.try_join_next().is_some() {}
                    if connections.len() >= 32 {
                        continue;
                    }
                    let (address, dir, prefix) = (address.clone(), dir.clone(), prefix.clone());
                    connections.spawn(async move {
                        let service = service_fn(move |req: Request<Incoming>| {
                            let path = req
                                .uri()
                                .path()
                                .strip_prefix(&prefix)
                                .filter(|_| {
                                    req.headers().get("host").and_then(|h| h.to_str().ok())
                                        == Some(address.as_str())
                                        && matches!(req.method().as_str(), "GET" | "HEAD")
                                })
                                .and_then(|raw| asset(&dir, raw));
                            async move {
                                let mut response = Response::builder()
                                    .header("Cache-Control", "no-store")
                                    .header("Referrer-Policy", "no-referrer")
                                    .header("X-Content-Type-Options", "nosniff");
                                let bytes = if let Some(file) = path
                                    && let Ok(body) = tokio::fs::read(&file).await
                                {
                                    response = response.header(
                                        "Content-Type",
                                        mime_guess::from_path(file)
                                            .first_or_octet_stream()
                                            .as_ref(),
                                    );
                                    Bytes::from(body)
                                } else {
                                    response = response.status(404);
                                    Bytes::new()
                                };
                                Ok::<_, Infallible>(response.body(Full::new(bytes)).unwrap())
                            }
                        });
                        let _ = tokio::time::timeout(
                            Duration::from_secs(15),
                            http1::Builder::new()
                                .keep_alive(false)
                                .serve_connection(TokioIo::new(stream), service),
                        )
                        .await;
                    });
                }
            });
            slot.insert(
                id.into(),
                Host {
                    origin,
                    root: root.into(),
                    token,
                    server,
                },
            );
        }
        let host = &slot[id];
        let mut url = reqwest::Url::parse(&host.origin)?;
        url.path_segments_mut().unwrap().push(&host.token).push(
            file.file_name()
                .and_then(|s| s.to_str())
                .context("Invalid filename")?,
        );
        Ok(url.into())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn local_page_serves_fresh_sibling_assets_only() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path().canonicalize()?;
        let mut hosts = HashMap::new();
        let file = root.join("a b.html");
        fs::write(&file, "one")?;
        let url = Host::serve(&mut hosts, "task", &file)?;
        assert_eq!(reqwest::get(&url).await?.text().await?, "one");
        fs::write(&file, "two")?;
        assert_eq!(reqwest::get(&url).await?.text().await?, "two");
        fs::write(root.join(".env"), "secret")?;
        assert!(asset(&root, "%2Eenv").is_none());
        assert!(asset(&root, "../outside").is_none());
        assert_eq!(
            reqwest::get(format!("{}/a%20b.html", hosts["task"].origin))
                .await?
                .status(),
            404
        );
        Ok(())
    }
}
