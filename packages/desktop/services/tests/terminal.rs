use serde_json::json;
use std::{fs, sync::mpsc, thread};

#[test]
fn workspace_terminal() {
    if std::env::var_os("SHUN_TERMINAL_TEST_CHILD").is_none() {
        let dir = tempfile::tempdir().unwrap();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .env("SHUN_HOME", dir.path())
            .env("SHUN_USER_DATA", dir.path())
            .env("SHUN_TERMINAL_TEST_CHILD", "1")
            .env("SHELL", if cfg!(windows) { "cmd.exe" } else { "/bin/sh" })
            .args(["--exact", "workspace_terminal"])
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }
    let root = shun_services::profile_dir();
    let state = root.join("state.json");
    let open = json!({"op":"open","workspace":root,"cols":80,"rows":12});
    let (out, frames) = async_channel::bounded(32);
    let (tx, rx) = mpsc::channel();

    fs::write(
        &state,
        r#"{"settings":{"plugins":[{"id":"terminal","enabled":false}]}}"#,
    )
    .unwrap();
    tx.send(open.clone()).unwrap();
    let err = shun_services::terminal::run(rx, &out).unwrap_err();
    assert_eq!(err.to_string(), "Terminal unavailable");

    fs::write(&state, "{}").unwrap();
    fs::write(root.join("check.txt"), "本地终端").unwrap();
    let (tx, rx) = mpsc::channel();
    let worker = thread::spawn(move || shun_services::terminal::run(rx, &out));
    tx.send(open).unwrap();
    let next = || {
        for _ in 0..500 {
            if let Ok(frame) = frames.try_recv() {
                return frame;
            }
            assert!(!frames.is_closed(), "terminal ended early");
            thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("terminal frame timeout");
    };
    assert_eq!(next()["lines"].as_array().unwrap().len(), 12);
    tx.send(json!({"op":"resize","cols":92,"rows":14})).unwrap();
    let cmd = if cfg!(windows) {
        "chcp 65001 >nul & type check.txt & echo END & exit 0\r"
    } else {
        "cat check.txt; stty size; exit 0\r"
    };
    tx.send(json!({"op":"write","data":cmd})).unwrap();
    loop {
        let frame = next();
        let lines = frame["lines"].as_array().unwrap();
        let text: String = lines
            .iter()
            .flat_map(|l| l.as_array().unwrap())
            .filter_map(|span| span["text"].as_str())
            .collect();
        if text.contains("[Process exited 0]") && text.contains("本地终端") {
            assert_eq!(lines.len(), 14);
            if !cfg!(windows) {
                assert!(text.contains("14 92"));
            }
            break;
        }
    }
    tx.send(json!({"op":"close"})).unwrap();
    worker.join().unwrap().unwrap();
}
