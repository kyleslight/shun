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
                while let Ok(Some(Ok(message))) =
                    tokio::time::timeout(Duration::from_secs(45), ws.next()).await
                {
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
                        "hello" => json!({"type":"hello.ack","heartbeat":true}),
                        "heartbeat" => {
                            json!({"type":"heartbeat.ack","at":jiff::Timestamp::now().as_millisecond()})
                        }
                        _ => continue,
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
