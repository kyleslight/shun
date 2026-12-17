use serde_json::json;
use shun_services::{Runtime, terminal};
use std::{sync::mpsc, time::Duration};

#[test]
fn desktop_session() -> anyhow::Result<()> {
    if std::env::var_os("SHUN_TEST_ISOLATED").is_none() {
        let root = tempfile::tempdir()?;
        let status = std::process::Command::new(std::env::current_exe()?)
            .env("SHUN_TEST_ISOLATED", "1")
            .env("SHUN_HOME", root.path())
            .env("SHUN_USER_DATA", root.path().join("data"))
            .args(["--exact", "desktop_session"])
            .status()?;
        let cli = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../native/target/release")
            .join(format!("shun{}", std::env::consts::EXE_SUFFIX));
        let stop = std::process::Command::new(cli)
            .env("SHUN_HOME", root.path())
            .env("SHUN_USER_DATA", root.path().join("data"))
            .args(["service", "stop"])
            .status()?;
        assert!(status.success() && stop.success());
        return Ok(());
    }
    let home = std::env::var("SHUN_HOME")?;
    let mut app = Runtime::new();
    let id = app.request(&json!({"op":"create","workspace":home}))?;
    let list = app.request(&json!({"op":"list"}))?;
    assert!(id.is_string() && list == json!([]));
    for op in ["open", "update"] {
        let state = app.request(&json!({"op":op,"id":id}))?;
        assert_eq!(state["turns"], json!([]));
    }
    let standalone = app.request(&json!({"op":"create","workspace":""}))?;
    app.request(&json!({"op":"open","id":standalone}))?;
    let folder = std::path::Path::new(&home)
        .join("standalone")
        .join(standalone.as_str().unwrap());
    std::fs::create_dir_all(&folder)?;
    let views = json!({"op":"workspace","id":standalone});
    assert_eq!(app.request(&views)?["preview"], false);
    std::fs::write(
        folder.join("index.html"),
        "<title>Preview</title><p>Loaded</p>",
    )?;
    let available = app.request(&views)?;
    assert_eq!(available["preview"], true);
    assert_eq!(available["files"], false);
    assert_eq!(available["review"], false);
    assert_eq!(available["terminal"], false);
    for op in ["review", "browse", "patch"] {
        assert!(app.request(&json!({"op":op,"id":standalone})).is_err());
    }
    if std::env::var_os("SHUN_TEST_BROWSER").is_some() {
        let page = app.request(&json!({"op":"browser-preview","id":standalone}))?;
        assert_eq!(page["title"], "Preview");
        assert!(page["screenshot"].as_str().unwrap().starts_with("iVBOR"));
    }
    std::fs::remove_file(folder.join("index.html"))?;
    assert_eq!(app.request(&views)?["preview"], false);
    app.request(&json!({"op":"open","id":id}))?;
    let (tx, rx) = mpsc::channel();
    let (out, frames) = async_channel::bounded(4);
    let worker = std::thread::spawn(move || terminal::run(rx, &out));
    tx.send(json!({"op":"open","workspace":home,"cols":120,"rows":20}))?;
    let command = if cfg!(windows) { "cd\r" } else { "pwd -P\r" };
    tx.send(json!({"op":"write","data":command}))?;
    let name = std::path::Path::new(&home)
        .file_name()
        .unwrap()
        .to_string_lossy();
    let mut found = false;
    for _ in 0..200 {
        if let Ok(frame) = frames.try_recv() {
            let text: String = frame["lines"]
                .as_array()
                .unwrap()
                .iter()
                .flat_map(|line| line.as_array().unwrap())
                .filter_map(|v| v["text"].as_str())
                .collect();
            if text.contains(name.as_ref()) {
                found = true;
                break;
            }
        }
        if worker.is_finished() {
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    drop(tx);
    worker.join().unwrap()?;
    assert!(found, "terminal workspace");
    Ok(())
}
