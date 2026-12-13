use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use sha2::{Digest, Sha512};
use std::{env, fs, path::PathBuf, process::Command, thread, time::Duration};

const RELEASES: &str = "https://github.com/kyleslight/shun/releases";
fn version(v: &str) -> Option<[u32; 3]> {
    let mut parts = v.split('.');
    let mut n = [0; 3];
    for p in &mut n {
        let s = parts.next()?;
        *p = s.parse().ok()?;
        if p.to_string() != s {
            return None;
        }
    }
    parts.next().is_none().then_some(n)
}
fn curl() -> Command {
    #[cfg(not(windows))]
    let mut cmd = Command::new("curl");
    #[cfg(windows)]
    let mut cmd = {
        use std::os::windows::process::CommandExt;
        let mut cmd = Command::new(
            env::var_os("SystemRoot")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
                .join("System32/curl.exe"),
        );
        cmd.creation_flags(0x08000000);
        cmd
    };
    cmd.args([
        "-q",
        "--proto",
        "=https",
        "--proto-redir",
        "=https",
        "-fsSL",
        "--connect-timeout",
        "8",
    ]);
    cmd
}
struct Release {
    v: String,
    name: String,
    digest: Vec<u8>,
    size: u64,
}
fn parse(feed: &str, appimage: bool) -> Option<Release> {
    let v = feed
        .lines()
        .find_map(|l| l.strip_prefix("version: "))?
        .trim();
    version(v)?;
    let name = if cfg!(windows) {
        format!("Shun-Setup-{v}-x64.exe")
    } else if appimage {
        format!("Shun-{v}-x86_64.AppImage")
    } else {
        format!("Shun-{v}-amd64.deb")
    };
    let section = feed
        .split("\n  - url: ")
        .skip(1)
        .find(|s| s.lines().next() == Some(&name))?;
    let field = |prefix: &str| {
        section
            .lines()
            .skip(1)
            .take_while(|l| l.starts_with("    "))
            .find_map(|l| l.trim().strip_prefix(prefix))
    };
    let size = field("size: ")?.parse().ok()?;
    let digest = STANDARD.decode(field("sha512: ")?).ok()?;
    if digest.len() != 64 || !(1..=1073741824).contains(&size) {
        return None;
    }
    Some(Release {
        v: v.into(),
        name,
        digest,
        size,
    })
}
fn latest() -> Option<Release> {
    let channel = if cfg!(windows) {
        "latest.yml"
    } else {
        "latest-linux.yml"
    };
    let output = curl()
        .args(["--max-time", "15", "--max-filesize", "1048576"])
        .arg(format!("{RELEASES}/latest/download/{channel}"))
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let release = parse(
        std::str::from_utf8(&output.stdout).ok()?,
        env::var_os("APPIMAGE").is_some(),
    )?;
    (version(&release.v)? > version(env!("SHUN_BUNDLE_VERSION"))?).then_some(release)
}
struct Package {
    _dir: tempfile::TempDir,
    path: PathBuf,
}
fn fetch(r: &Release) -> Option<Package> {
    let dir = tempfile::tempdir().ok()?;
    let path = dir.path().join(&r.name);
    let status = curl()
        .args([
            "--max-time",
            "600",
            "--max-filesize",
            &r.size.to_string(),
            "-o",
        ])
        .arg(&path)
        .arg(format!("{RELEASES}/download/v{}/{}", r.v, r.name))
        .status()
        .ok()?;
    if !status.success() || fs::metadata(&path).ok()?.len() != r.size {
        return None;
    }
    let mut sha = Sha512::new();
    use std::io::Read;
    let mut file = fs::File::open(&path).ok()?;
    let mut buf = [0; 65536];
    loop {
        let n = file.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        sha.update(&buf[..n]);
    }
    if sha.finalize()[..] != r.digest {
        return None;
    }
    Some(Package { _dir: dir, path })
}
impl Package {
    fn install(&self) -> std::io::Result<()> {
        let mut stop = Command::new(
            env::current_exe()?
                .with_file_name("bin")
                .join(format!("shun{}", env::consts::EXE_SUFFIX)),
        );
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            stop.creation_flags(0x08000000);
        }
        if !stop.args(["service", "stop"]).status()?.success() {
            return Err(std::io::Error::other("busy"));
        }
        #[cfg(windows)]
        Command::new(&self.path).spawn()?;
        #[cfg(target_os = "linux")]
        if let Some(image) = env::var_os("APPIMAGE") {
            use std::os::unix::fs::PermissionsExt;
            let image = PathBuf::from(image).canonicalize()?;
            let mut staged = tempfile::NamedTempFile::new_in(image.parent().unwrap())?;
            std::io::copy(&mut fs::File::open(&self.path)?, staged.as_file_mut())?;
            staged
                .as_file()
                .set_permissions(fs::Permissions::from_mode(0o755))?;
            staged.as_file().sync_all()?;
            staged.persist(&image)?;
        } else {
            if !Command::new("xdg-open").arg(&self.path).spawn().is_ok() {
                return Err(std::io::Error::other("installer unavailable"));
            }
        }
        Ok(())
    }
}
#[derive(Default)]
enum State {
    #[default]
    Idle,
    Offer(String),
    Downloading,
    Ready(Package),
    Retry,
}
#[derive(Default)]
pub struct Updater {
    state: State,
    action: Option<std::sync::mpsc::Sender<()>>,
}
impl Updater {
    pub fn start(cx: &mut Context<Desktop>) -> Self {
        if cfg!(debug_assertions) || env::args().any(|a| a == "--probe") {
            return Self::default();
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let (events, states) = async_channel::unbounded();
        cx.spawn(async move |this, cx| {
            while let Ok(state) = states.recv().await {
                if this
                    .update(cx, |s, cx| {
                        s.updater.state = state;
                        cx.notify()
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        thread::spawn(move || {
            let mut delay = Duration::from_secs(4);
            let mut offer = None;
            loop {
                match rx.recv_timeout(delay) {
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                    Ok(()) if offer.is_some() => {
                        let _ = events.send_blocking(State::Downloading);
                        if let Some(p) = fetch(offer.as_ref().unwrap()) {
                            let _ = events.send_blocking(State::Ready(p));
                            break;
                        }
                        let _ = events.send_blocking(State::Retry);
                    }
                    _ => {
                        if let Some(r) = latest() {
                            let _ = events.send_blocking(State::Offer(r.v.clone()));
                            offer = Some(r);
                        }
                    }
                }
                delay = Duration::from_secs(600);
            }
        });
        Self {
            state: State::Idle,
            action: Some(tx),
        }
    }
    pub fn control(&self, cx: &Context<Desktop>) -> Option<impl IntoElement> {
        let label = match &self.state {
            State::Idle => return None,
            State::Offer(v) => format!("{} v{v}", theme::tr("Update", "更新")),
            State::Downloading => theme::tr("Downloading…", "下载中…").into(),
            State::Ready(_) => theme::tr("Install & quit", "安装并退出").into(),
            State::Retry => theme::tr("Retry", "重试").into(),
        };
        Some(
            div()
                .id("app-update")
                .ml_auto()
                .text_size(px(11.))
                .text_color(rgb(theme::accent()))
                .child(label)
                .when(!matches!(self.state, State::Downloading), |d| {
                    d.cursor_pointer().on_click(cx.listener(|s, _, _, cx| {
                        let u = &mut s.updater;
                        if let State::Ready(p) = &u.state {
                            if p.install().is_ok() {
                                if let State::Ready(p) = std::mem::take(&mut u.state) {
                                    if !p.path.to_string_lossy().ends_with(".AppImage") {
                                        let _ = p._dir.keep();
                                    }
                                }
                                cx.quit();
                            }
                        } else if let Some(tx) = &u.action {
                            let _ = tx.send(());
                        }
                    }))
                }),
        )
    }
}
