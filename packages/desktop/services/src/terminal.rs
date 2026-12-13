use super::*;
use portable_pty::{CommandBuilder, PtySize, native_pty_system};
use std::{
    io::{Read, Write},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    thread,
};
fn color(c: vt100::Color) -> (String, u8) {
    match c {
        vt100::Color::Idx(i) => (i.to_string(), 0),
        vt100::Color::Rgb(r, g, b) => (
            ((r as u32) << 16 | (g as u32) << 8 | b as u32).to_string(),
            1,
        ),
        _ => (String::new(), 0),
    }
}
fn frame(s: &vt100::Screen, exited: bool) -> V {
    let (h, w) = s.size();
    let mut lines = vec![];
    for r in 0..h {
        let mut spans: Vec<V> = vec![];
        let mut buf = String::new();
        let mut style = String::new();
        for col in 0..w {
            let Some(c) = s.cell(r, col) else { continue };
            if c.is_wide_continuation() {
                continue;
            }
            let (fg, f) = color(c.fgcolor());
            let (bg, b) = color(c.bgcolor());
            let next = format!(
                "{fg},{bg},{},{},{},{},{f},{b}",
                c.bold() as u8,
                c.italic() as u8,
                c.underline() as u8,
                c.inverse() as u8
            );
            if next != style {
                if !buf.is_empty() {
                    spans.push(json!({"text":buf,"style":style}));
                    buf.clear()
                }
                style = next
            }
            buf.push_str(if c.contents().is_empty() {
                " "
            } else {
                c.contents()
            })
        }
        if !buf.is_empty() {
            spans.push(json!({"text":buf,"style":style}))
        }
        lines.push(spans)
    }
    let (y, x) = s.cursor_position();
    json!({"lines":lines,"x":x,"y":y,"exited":exited||s.hide_cursor()||s.scrollback()>0})
}
fn size(v: &V) -> PtySize {
    PtySize {
        rows: v["rows"].as_u64().unwrap_or(24).clamp(1, 300) as u16,
        cols: v["cols"].as_u64().unwrap_or(80).clamp(2, 500) as u16,
        ..Default::default()
    }
}
struct Session(Box<dyn portable_pty::Child + Send + Sync>);
impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
pub fn run(input: mpsc::Receiver<V>, out: &async_channel::Sender<V>) -> Result<()> {
    let first = input.recv()?;
    ensure!(
        first["op"] == "open" && workspace::terminal_allowed(),
        "Terminal unavailable"
    );
    let dir = Path::new(text(&first, "workspace")).canonicalize()?;
    ensure!(dir.is_dir(), "Missing workspace");
    let rev = Arc::new(AtomicU64::new(0));
    let _watch = workspace::watcher(rev.clone())?;
    let mut known = 0;
    let grid = size(&first);
    let pair = native_pty_system().openpty(grid)?;
    let mut cmd = CommandBuilder::new_default_prog();
    cmd.cwd(dir);
    cmd.env("TERM", "xterm-256color");
    let mut child = Session(pair.slave.spawn_command(cmd)?);
    drop(pair.slave);
    let mut writer = pair.master.take_writer()?;
    let mut reader = pair.master.try_clone_reader()?;
    let (tx, rx) = mpsc::sync_channel(32);
    thread::spawn(move || {
        let mut bytes = [0; 16384];
        while let Ok(n) = reader.read(&mut bytes) {
            if n == 0 || tx.send(bytes[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    let mut parser = vt100::Parser::new(grid.rows, grid.cols, 10000);
    let mut dirty = true;
    let mut exited = false;
    loop {
        let event = match input.recv_timeout(Duration::from_millis(if exited { 250 } else { 16 })) {
            Ok(v) => Some(v),
            Err(mpsc::RecvTimeoutError::Timeout) => None,
            Err(_) => break,
        };
        let ver = rev.load(Ordering::Relaxed);
        if ver != known {
            ensure!(workspace::terminal_allowed(), "Terminal disabled");
            known = ver
        }
        for bytes in rx.try_iter().take(32) {
            parser.process(&bytes);
            dirty = true
        }
        if let Some(v) = event {
            match text(&v, "op") {
                "close" => break,
                "resize" => {
                    let sz = size(&v);
                    pair.master.resize(sz)?;
                    parser.screen_mut().set_size(sz.rows, sz.cols)
                }
                "scroll" => {
                    let n = parser
                        .screen()
                        .scrollback()
                        .saturating_add_signed(-(v["lines"].as_f64().unwrap_or_default() as isize));
                    parser.screen_mut().set_scrollback(n)
                }
                "write" if !exited => {
                    parser.screen_mut().set_scrollback(0);
                    let mut content = text(&v, "data").to_owned();
                    if v["paste"] == true {
                        content = content.replace("\r\n", "\r").replace('\n', "\r");
                        if parser.screen().bracketed_paste() {
                            content = format!("\x1b[200~{content}\x1b[201~")
                        }
                    }
                    writer.write_all(content.as_bytes())?;
                    writer.flush()?;
                }
                _ => {}
            }
            dirty = true
        }
        if !exited && let Some(status) = child.0.try_wait()? {
            exited = true;
            parser.process(format!("\r\n[Process exited {}]", status.exit_code()).as_bytes());
            dirty = true
        }
        if dirty && !out.is_full() {
            if out.send_blocking(frame(parser.screen(), exited)).is_err() {
                break;
            }
            dirty = false
        }
    }
    Ok(())
}
