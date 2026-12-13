// The macOS channel uses the same ZIP, version and checksums as earlier builds.
use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use sha2::{Digest, Sha256, Sha512};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Mutex, mpsc},
    thread,
    time::Duration,
};
use tempfile::TempDir;

const DIRECT: &str = "https://github.com/kyleslight/shun/releases/latest/download/";
const MIRRORS: [&str; 3] = [
    "https://gh-proxy.com",
    "https://ghfast.top",
    "https://ghproxy.net",
];
const CHANNEL: &str = "latest-mac.yml";
const REQUIREMENT: &str = r#"=anchor apple generic and identifier "com.shun.harness" and certificate leaf[subject.OU] = "YSXW72Z4XV" and certificate leaf[field.1.2.840.113635.100.6.1.13] exists"#;
const ARCH: &str = if cfg!(target_arch = "aarch64") {
    "arm64"
} else {
    "x64"
};

fn version(v: &str) -> Option<[u32; 3]> {
    let mut parts = v.split('.');
    let mut result = [0; 3];
    for n in &mut result {
        let part = parts.next()?;
        *n = part.parse().ok()?;
        if part != n.to_string() {
            return None;
        }
    }
    parts.next().is_none().then_some(result)
}

#[derive(Clone, PartialEq, Debug)]
struct Release {
    version: String,
    name: String,
    digest: Vec<u8>,
    size: u64,
}
fn parse(body: &str) -> Option<Release> {
    let v = body
        .lines()
        .find_map(|l| l.strip_prefix("version:"))?
        .trim();
    version(v)?;
    let name = format!("Shun-{v}-{ARCH}-mac.zip");
    let mut files = body.split("\n  - url: ");
    files.next();
    for file in files {
        let mut lines = file.lines();
        if lines.next()?.trim() != name {
            continue;
        }
        let mut digest = None;
        let mut size = None;
        for line in lines.take_while(|l| l.starts_with("    ")) {
            if let Some(d) = line.trim().strip_prefix("sha512:") {
                digest = STANDARD.decode(d.trim()).ok()
            }
            if let Some(s) = line.trim().strip_prefix("size:") {
                size = s.trim().parse().ok()
            }
        }
        return Some(Release {
            version: v.into(),
            name,
            digest: digest.filter(|d| d.len() == 64)?,
            size: size.filter(|s| (1..=1_073_741_824u64).contains(s))?,
        });
    }
    None
}

fn curl(url: &str, seconds: &str) -> Command {
    let mut c = Command::new("/usr/bin/curl");
    let protocol = if cfg!(test) && url.starts_with("file:///") {
        "=file"
    } else {
        "=https"
    };
    c.args([
        "-q",
        "--proto",
        protocol,
        "--proto-redir",
        "=https",
        "-fsSL",
        "--connect-timeout",
        "6",
        "--max-time",
        seconds,
        "--url",
        url,
    ]);
    c
}
fn metadata(url: &str) -> Option<String> {
    let o = curl(url, "6")
        .args(["--max-filesize", "1048576"])
        .output()
        .ok()?;
    o.status
        .success()
        .then(|| String::from_utf8(o.stdout).ok())
        .flatten()
}
#[derive(Clone)]
struct Source {
    base: String,
    mirror: bool,
}
fn sources() -> Vec<Source> {
    let mut all = vec![Source {
        base: DIRECT.into(),
        mirror: false,
    }];
    if let Ok(base) = std::env::var("SHUN_UPDATE_BASE")
        && base.trim().starts_with("https://")
    {
        all.insert(
            0,
            Source {
                base: format!("{}/", base.trim().trim_end_matches('/')),
                mirror: false,
            },
        );
    }
    all.extend(MIRRORS.map(|m| Source {
        base: format!("{m}/{DIRECT}"),
        mirror: true,
    }));
    all
}
struct Candidate {
    source: Source,
    release: Release,
    latency: Duration,
    speed: f64,
}
fn check(all: Vec<Source>) -> Vec<Candidate> {
    let jobs: Vec<_> = all
        .into_iter()
        .map(|source| {
            thread::spawn(move || {
                let start = Instant::now();
                let release = parse(&metadata(&format!("{}{CHANNEL}", source.base))?)?;
                Some(Candidate {
                    source,
                    release,
                    latency: start.elapsed(),
                    speed: 0.,
                })
            })
        })
        .collect();
    let mut items: Vec<_> = jobs
        .into_iter()
        .filter_map(|j| j.join().ok().flatten())
        .collect();
    items.sort_by_key(|c| (c.source.mirror, c.latency));
    items
}
fn rank(items: &mut [Candidate]) {
    if items.len() < 2 {
        return;
    }
    thread::scope(|scope| {
        for item in items.iter_mut() {
            scope.spawn(move || {
                let url = format!("{}{}", item.source.base, item.release.name);
                if let Ok(o) = curl(&url, "8")
                    .args([
                        "--range",
                        "0-1048575",
                        "--max-filesize",
                        "1048576",
                        "-o",
                        "/dev/null",
                        "-w",
                        "%{speed_download}",
                    ])
                    .output()
                    && o.status.success()
                {
                    item.speed = String::from_utf8_lossy(&o.stdout).parse().unwrap_or(0.);
                }
            });
        }
    });
    prioritize(items)
}
fn prioritize(items: &mut [Candidate]) {
    items.sort_by(|a, b| b.speed.total_cmp(&a.speed).then(a.latency.cmp(&b.latency)));
    if let Some(best) = items.first()
        && let Some(i) = items
            .iter()
            .position(|c| !c.source.mirror && c.speed >= best.speed * 0.5)
    {
        items[..=i].rotate_right(1)
    }
}
fn checksum(body: &str, name: &str) -> Option<String> {
    body.lines().find_map(|l| {
        let (digest, path) = l.trim().split_once(char::is_whitespace)?;
        (digest.len() == 64
            && digest.bytes().all(|b| b.is_ascii_hexdigit())
            && path.trim().trim_start_matches('*').rsplit('/').next() == Some(name))
        .then(|| digest.to_ascii_lowercase())
    })
}
fn published(release: &Release) -> Option<String> {
    sources().into_iter().filter(|s| !s.mirror).find_map(|s| {
        let base = s.base.replace(
            "/releases/latest/download/",
            &format!("/releases/download/v{}/", release.version),
        );
        checksum(&metadata(&format!("{base}SHA256SUMS.txt"))?, &release.name)
    })
}
fn download(item: &Candidate, file: &Path, progress: impl Fn(u8)) -> Option<String> {
    let r = &item.release;
    let mut output = fs::File::create(file).ok()?;
    let mut child = curl(&format!("{}{}", item.source.base, r.name), "600")
        .args([
            "--speed-time",
            "20",
            "--speed-limit",
            "1024",
            "--max-filesize",
            &r.size.to_string(),
        ])
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    let result = (|| {
        let mut pipe = child.stdout.take()?;
        let mut buf = [0; 65536];
        let (mut hash, mut digest) = (Sha512::new(), Sha256::new());
        let mut total = 0;
        let mut shown = 0;
        loop {
            let n = pipe.read(&mut buf).ok()?;
            if n == 0 {
                break;
            }
            total += n as u64;
            if total > r.size {
                return None;
            }
            output.write_all(&buf[..n]).ok()?;
            hash.update(&buf[..n]);
            digest.update(&buf[..n]);
            let percent = (total * 99 / r.size) as u8;
            if percent != shown {
                progress(percent);
                shown = percent
            }
        }
        if total != r.size || hash.finalize()[..] != r.digest {
            return None;
        }
        Some(
            digest
                .finalize()
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect(),
        )
    })();
    if result.is_none() {
        let _ = child.kill();
    }
    child.wait().ok()?.success().then_some(result).flatten()
}

fn bundle() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let root = exe.ancestors().nth(3)?;
    (exe == root.join("Contents/MacOS/shun-desktop") && root.extension()? == "app")
        .then(|| root.to_owned())
}
fn valid(app: &Path, v: &str) -> bool {
    if app.is_symlink() || !app.join("Contents/MacOS/shun").is_file() {
        return false;
    }
    let Ok(out) = Command::new("/usr/bin/plutil")
        .args(["-extract", "CFBundleShortVersionString", "raw", "-o", "-"])
        .arg(app.join("Contents/Info.plist"))
        .output()
    else {
        return false;
    };
    out.status.success()
        && String::from_utf8_lossy(&out.stdout).trim() == v
        && Command::new("/usr/bin/codesign")
            .args(["--verify", "--deep", "--strict", "-R", REQUIREMENT])
            .arg(app)
            .status()
            .is_ok_and(|s| s.success())
        && Command::new("/usr/bin/lipo")
            .arg(app.join("Contents/MacOS/shun-desktop"))
            .args(["-verify_arch", if ARCH == "x64" { "x86_64" } else { ARCH }])
            .status()
            .is_ok_and(|s| s.success())
}

struct Ready {
    dir: TempDir,
    version: String,
    automatic: bool,
}
fn stage(parent: &Path, mut items: Vec<Candidate>, progress: impl Fn(u8)) -> Option<Ready> {
    let selected = items.first()?.release.clone();
    items.retain(|c| c.release == selected);
    let trusted = items.iter().any(|c| !c.source.mirror);
    rank(&mut items);
    for item in items.iter().take(2) {
        let dir = tempfile::Builder::new()
            .prefix(".shun-update-")
            .tempdir_in(parent)
            .ok()?;
        let zip = dir.path().join("package.zip");
        let Some(digest) = download(item, &zip, &progress) else {
            continue;
        };
        let mut automatic = true;
        if item.source.mirror {
            match published(&selected) {
                Some(expected) if expected != digest => continue,
                None if !trusted => continue,
                None => automatic = false,
                _ => {}
            }
        }
        if !Command::new("/usr/bin/ditto")
            .args(["-x", "-k"])
            .arg(&zip)
            .arg(dir.path())
            .status()
            .ok()?
            .success()
        {
            continue;
        }
        fs::remove_file(zip).ok()?;
        if valid(&dir.path().join("Shun.app"), &selected.version) {
            return Some(Ready {
                dir,
                version: selected.version,
                automatic,
            });
        }
    }
    None
}

fn exchange(app: &Path, next: &Path) -> bool {
    let (Ok(a), Ok(b)) = (
        std::ffi::CString::new(app.as_os_str().as_encoded_bytes()),
        std::ffi::CString::new(next.as_os_str().as_encoded_bytes()),
    ) else {
        return false;
    };
    // Same-volume atomic exchange leaves the previous signed app available for rollback.
    unsafe { libc::renamex_np(a.as_ptr(), b.as_ptr(), libc::RENAME_SWAP) == 0 }
}
fn launch(app: &Path) -> bool {
    Command::new("/usr/bin/open")
        .arg(app)
        .status()
        .is_ok_and(|s| s.success())
}
fn apply() -> Option<()> {
    let app = bundle()?;
    let mut args = std::env::args_os().skip(2);
    let dir = PathBuf::from(args.next()?);
    let v = args.next()?.into_string().ok()?;
    let restart = args.next()? == "restart";
    let pid = args.next()?.into_string().ok()?.parse::<i32>().ok()?;
    if dir.parent() != app.parent()
        || !dir.file_name()?.to_str()?.starts_with(".shun-update-")
        || dir.canonicalize().ok()? != dir
        || version(&v)? <= version(env!("SHUN_BUNDLE_VERSION"))?
        || pid <= 1
    {
        return None;
    }
    for _ in 0..300 {
        if unsafe { libc::kill(pid, 0) } != 0 {
            break;
        }
        thread::sleep(Duration::from_millis(100))
    }
    if unsafe { libc::kill(pid, 0) } == 0 {
        return None;
    }
    let next = dir.join("Shun.app");
    if !valid(&next, &v) || !valid(&app, env!("SHUN_BUNDLE_VERSION")) {
        if restart {
            launch(&app);
        }
        return None;
    }
    let stopped = Command::new(app.join("Contents/MacOS/shun"))
        .args(["service", "stop"])
        .status()
        .is_ok_and(|s| s.success());
    let swapped = stopped && exchange(&app, &next);
    if restart && !launch(&app) && swapped && exchange(&app, &next) {
        launch(&app);
    }
    if swapped && valid(&next, env!("SHUN_BUNDLE_VERSION")) {
        let _ = fs::remove_dir_all(next);
    }
    let _ = fs::remove_dir(dir);
    swapped.then_some(())
}
pub fn installer() {
    if std::env::args_os()
        .nth(1)
        .is_some_and(|a| a == "--install-shun-update")
    {
        std::process::exit(if apply().is_some() { 0 } else { 1 });
    }
}

#[derive(Default, Clone)]
enum State {
    #[default]
    Idle,
    Available(String),
    Downloading(u8),
    Ready(bool),
    Retry,
}
#[derive(Default)]
pub struct Updater {
    state: State,
    action: Option<mpsc::Sender<()>>,
    restart: Arc<std::sync::atomic::AtomicBool>,
}
impl Updater {
    pub fn start(cx: &mut Context<Desktop>) -> Self {
        let Some(app) = bundle() else {
            return Self::default();
        };
        if std::env::args_os().any(|a| a == "--probe") {
            return Self::default();
        }
        let (tx, rx) = mpsc::channel();
        let (events, states) = async_channel::unbounded();
        let ready = Arc::new(Mutex::new(None::<Ready>));
        let staged = ready.clone();
        let restart = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let explicit = restart.clone();
        App::on_app_quit(cx, move |_| {
            let restart = explicit.load(std::sync::atomic::Ordering::Relaxed);
            if let Some(r) = ready.lock().unwrap().take()
                && (restart || r.automatic)
                && let Ok(exe) = std::env::current_exe()
            {
                use std::os::unix::process::CommandExt;
                if Command::new(exe)
                    .arg("--install-shun-update")
                    .arg(r.dir.path())
                    .arg(r.version)
                    .arg(if restart { "restart" } else { "quit" })
                    .arg(std::process::id().to_string())
                    .process_group(0)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .is_ok()
                {
                    let _ = r.dir.keep();
                }
            }
            async {}
        })
        .detach();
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
            let current = env!("SHUN_BUNDLE_VERSION");
            if !valid(&app, current) {
                return;
            }
            let mut delay = Duration::from_secs(3);
            let mut offer = None;
            let mut preferred: Option<(Source, Instant)> = None;
            loop {
                match rx.recv_timeout(delay) {
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    Ok(()) if offer.is_some() => {
                        let _ = events.send_blocking(State::Downloading(0));
                        let mut candidates = check(sources());
                        candidates.retain(|c| Some(&c.release.version) == offer.as_ref());
                        let result = stage(app.parent().unwrap(), candidates, |p| {
                            let _ = events.send_blocking(State::Downloading(p));
                        });
                        if let Some(r) = result {
                            let automatic = r.automatic;
                            *staged.lock().unwrap() = Some(r);
                            let _ = events.send_blocking(State::Ready(automatic));
                            break;
                        }
                        offer = None;
                        preferred = None;
                        let _ = events.send_blocking(State::Retry);
                        continue;
                    }
                    _ => {}
                }
                delay = Duration::from_secs(600);
                // Cache the selected route, never the release metadata.
                let mut found = preferred
                    .as_ref()
                    .filter(|(_, at)| at.elapsed() < Duration::from_secs(1800))
                    .map(|(source, _)| check(vec![source.clone()]))
                    .unwrap_or_default();
                if found.is_empty() {
                    found = check(sources());
                    preferred = found.first().map(|c| (c.source.clone(), Instant::now()));
                }
                if let Some(first) = found.first() {
                    if version(&first.release.version) > version(current) {
                        offer = Some(first.release.version.clone());
                        let _ =
                            events.send_blocking(State::Available(first.release.version.clone()));
                    } else {
                        offer = None;
                        let _ = events.send_blocking(State::Idle);
                    }
                }
            }
        });
        Self {
            state: State::Idle,
            action: Some(tx),
            restart,
        }
    }
    pub fn control(&self, cx: &Context<Desktop>) -> Option<impl IntoElement> {
        let label = match &self.state {
            State::Idle => return None,
            State::Available(v) => format!("{} v{v}", theme::tr("Update", "更新")),
            State::Downloading(n) => format!("{} {n}%", theme::tr("Downloading", "下载中")),
            State::Ready(true) => theme::tr("Restart", "重启更新").into(),
            State::Ready(false) => theme::tr("Review update", "确认更新").into(),
            State::Retry => theme::tr("Retry", "重试更新").into(),
        };
        let busy = matches!(self.state, State::Downloading(_));
        Some(
            div()
                .id("app-update")
                .ml_auto()
                .min_w_0()
                .truncate()
                .text_size(px(11.))
                .text_color(rgb(theme::accent()))
                .child(label)
                .when(!busy, |d| {
                    d.cursor_pointer().on_click(cx.listener(|s, _, _, cx| {
                        let u = &mut s.updater;
                        match u.state {
                            State::Ready(_) => {
                                u.restart.store(true, std::sync::atomic::Ordering::Relaxed);
                                cx.quit()
                            }
                            State::Available(_) | State::Retry => {
                                if let Some(tx) = &u.action {
                                    let _ = tx.send(());
                                }
                                if matches!(u.state, State::Available(_)) {
                                    u.state = State::Downloading(0);
                                }
                                cx.notify()
                            }
                            _ => {}
                        }
                    }))
                }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[::core::prelude::v1::test]
    fn stable_matching_architecture_only() {
        let yaml = format!(
            "version: 2.0.1\nfiles:\n  - url: Shun-2.0.1-{ARCH}-mac.zip\n    sha512: {}\n    size: 300\n",
            STANDARD.encode([1; 64])
        );
        let r = parse(&yaml).unwrap();
        assert!(version(&r.version) > version("1.99.9"));
        assert!(parse(&yaml.replace("2.0.1", "2.0.1-beta")).is_none());
        assert!(parse(&yaml.replace(ARCH, "other")).is_none());
        assert!(parse(&yaml.replace("Shun-", "../Shun-")).is_none());
        let hash = "ab".repeat(32);
        assert_eq!(
            checksum(&format!("{hash}  macos/{}", r.name), &r.name),
            Some(hash)
        );
        let candidate = |mirror, speed| Candidate {
            source: Source {
                base: String::new(),
                mirror,
            },
            release: r.clone(),
            speed,
            latency: Duration::ZERO,
        };
        let mut items = [candidate(true, 200.), candidate(false, 100.)];
        prioritize(&mut items);
        assert!(!items[0].source.mirror);
        items[0].speed = 99.;
        prioritize(&mut items);
        assert!(items[0].source.mirror);
    }
    #[::core::prelude::v1::test]
    fn local_feed_rejects_truncated_and_corrupt_downloads() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path();
        let name = format!("Shun-2.0.1-{ARCH}-mac.zip");
        let digest = STANDARD.encode(Sha512::digest(b"test"));
        let feed = format!(
            "version: 2.0.1\nfiles:\n  - url: {name}\n    sha512: {digest}\n    size: 4\n"
        );
        fs::write(path.join(CHANNEL), feed).unwrap();
        let source = Source {
            base: format!("file://{}/", path.display()),
            mirror: false,
        };
        let items = check(vec![source]);
        assert_eq!(items.len(), 1);
        let dest = path.join("download");
        for bytes in ["tes", "tEst", "test!", "test"] {
            fs::write(path.join(&name), bytes).unwrap();
            let result = download(&items[0], &dest, |_| {});
            assert_eq!(result.is_some(), bytes == "test");
        }
    }

    #[::core::prelude::v1::test]
    fn atomic_install_can_restore_previous_bundle() {
        let root = tempfile::tempdir().unwrap();
        let a = root.path().join("old");
        let b = root.path().join("new");
        fs::create_dir(&a).unwrap();
        fs::create_dir(&b).unwrap();
        fs::write(a.join("original"), "1").unwrap();
        assert!(exchange(&a, &b));
        assert!(b.join("original").is_file());
        assert!(exchange(&a, &b));
        assert!(a.join("original").is_file());
    }
    #[::core::prelude::v1::test]
    #[ignore = "requires a signed local macOS distribution"]
    fn signed_package_roundtrip() {
        let path = PathBuf::from(std::env::var_os("SHUN_UPDATE_FIXTURE").unwrap())
            .canonicalize()
            .unwrap();
        let source = Source {
            base: format!("file://{}/", path.display()),
            mirror: false,
        };
        let mut items = check(vec![source]);
        assert_eq!(items.len(), 1);
        let tmp = tempfile::tempdir().unwrap();
        let progress = std::cell::Cell::new(0);
        let v = items[0].release.version.clone();
        items[0].release.digest[0] ^= 1;
        assert!(download(&items[0], &tmp.path().join("bad"), |_| {}).is_none());
        items[0].release.digest[0] ^= 1;
        let ready = stage(tmp.path(), items, |p| progress.set(p)).unwrap();
        assert_eq!(progress.get(), 99);
        let staged = ready.dir.path().join("Shun.app");
        assert!(valid(&staged, &v));
        // Use only a disposable destination, never the installed application.
        let destination = tmp.path().join("Shun.app");
        fs::create_dir(&destination).unwrap();
        fs::write(destination.join("previous"), b"original").unwrap();
        assert!(exchange(&destination, &staged));
        assert!(valid(&destination, &v));
        assert!(exchange(&destination, &staged));
        assert_eq!(fs::read(destination.join("previous")).unwrap(), b"original");
    }
}
