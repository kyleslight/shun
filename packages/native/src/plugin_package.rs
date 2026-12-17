use super::*;
use std::io::{Cursor, Read, Write};
use wasmi::{Config, Engine, Linker, Module, Store, StoreLimitsBuilder};

const MAX: usize = 4 * 1024 * 1024;
const ABI: &str = "shun-text-v1";
fn valid_id(id: &str) -> bool {
    id.len() <= 48
        && id.split('-').all(|s| {
            !s.is_empty()
                && s.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
        && !matches!(
            id,
            "sites"
                | "git-workbench"
                | "browser-preview"
                | "file-manager"
                | "terminal"
                | "shun"
                | "tool-search"
        )
        && !id.starts_with("shun-")
}
fn validate(m: &V) -> Result<()> {
    ensure!(valid_id(text(m, "id")), "Invalid or reserved plugin ID");
    ensure!(
        m["schemaVersion"] == 1 && m["wasm"]["abi"] == ABI && m["wasm"]["entry"] == "tool.wasm",
        "Unsupported package format"
    );
    ensure!(
        m.get("distribution").is_none()
            && m["permissions"] == json!([])
            && m["contributes"] == json!({}),
        "This format only supports isolated text tools"
    );
    for (key, n) in [
        ("name", 100),
        ("description", 500),
        ("publisher", 100),
        ("version", 50),
    ] {
        ensure!(
            (1..=n).contains(&text(m, key).trim().chars().count()),
            "Invalid {key}"
        )
    }
    semver::Version::parse(text(m, "version"))?;
    Ok(())
}
fn invoke(bytes: &[u8], input: &str) -> Result<String> {
    ensure!(
        input.len() <= 65536 && bytes.len() <= MAX,
        "Plugin size limit exceeded"
    );
    let mut cfg = Config::default();
    cfg.consume_fuel(true);
    let engine = Engine::new(&cfg);
    let module = Module::new(&engine, bytes)?;
    ensure!(
        module.imports().next().is_none(),
        "External imports are unavailable"
    );
    let mut store = Store::new(
        &engine,
        StoreLimitsBuilder::new()
            .memory_size(16 << 20)
            .memories(1)
            .tables(1)
            .table_elements(4096)
            .build(),
    );
    store.limiter(|s| s);
    store.set_fuel(5_000_000)?;
    let instance = Linker::new(&engine)
        .instantiate(&mut store, &module)?
        .ensure_no_start(&mut store)?;
    let memory = instance
        .get_memory(&store, "memory")
        .context("Missing memory")?;
    let offset = instance
        .get_typed_func::<(), u32>(&store, "buffer")?
        .call(&mut store, ())? as usize;
    memory.write(&mut store, offset, input.as_bytes())?;
    let size = instance
        .get_typed_func::<u32, u32>(&store, "run")?
        .call(&mut store, input.len() as u32)? as usize;
    ensure!(size <= 65536, "Plugin output too long");
    let mut out = vec![0; size];
    memory.read(&store, offset, &mut out)?;
    Ok(String::from_utf8(out)?)
}
fn name(id: &str) -> String {
    format!("plugin_{}", id.replace('-', "_"))
}
pub fn register(tools: &mut Vec<V>, packages: &[(V, PathBuf)]) {
    for (m, dir) in packages {
        if m["enabled"] == true
            && m["installed"] == true
            && validate(m).is_ok()
            && dir.join("tool.wasm").is_file()
        {
            tools.push(json!({"type":"function","function":{"name":name(text(m,"id")),"description":m["description"],"parameters":{"type":"object","required":["input"],"properties":{"input":{"type":"string","maxLength":65536}},"additionalProperties":false}}}));
        }
    }
}
pub fn call(tool: &str, input: &str) -> Result<String> {
    let (m, dir) = plugins::packages()?
        .into_iter()
        .find(|(m, _)| {
            m["enabled"] == true && m["installed"] == true && name(text(m, "id")) == tool
        })
        .context("Plugin unavailable")?;
    validate(&m)?;
    let path = plugins::inside(&dir, "tool.wasm")?;
    ensure!(
        path.metadata()?.len() <= MAX as u64,
        "Plugin size limit exceeded"
    );
    invoke(&fs::read(path)?, input)
}
use publisher::digest;
struct Package {
    manifest: V,
    wasm: Vec<u8>,
}
impl Package {
    fn check(&self) -> Result<()> {
        validate(&self.manifest)?;
        invoke(&self.wasm, "Shun")?;
        Ok(())
    }
    fn pack(&self) -> Result<Vec<u8>> {
        self.check()?;
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored)
            .last_modified_time(zip::DateTime::default());
        writer.start_file("manifest.json", options)?;
        writer.write_all(&serde_json::to_vec(&self.manifest)?)?;
        writer.start_file("tool.wasm", options)?;
        writer.write_all(&self.wasm)?;
        Ok(writer.finish()?.into_inner())
    }
    fn read(bytes: &[u8]) -> Result<Self> {
        ensure!(bytes.len() <= MAX + 65536, "Archive too large");
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes))?;
        ensure!(archive.len() == 2, "Expected two package entries");
        let mut read = |key: &str, max: usize| -> Result<Vec<u8>> {
            let file = archive.by_name(key)?;
            ensure!(
                file.is_file() && !file.is_symlink() && file.size() <= max as u64,
                "Invalid package entry"
            );
            let mut buf = vec![];
            file.take(max as u64 + 1).read_to_end(&mut buf)?;
            ensure!(buf.len() <= max, "Entry too large");
            Ok(buf)
        };
        let pkg = Self {
            manifest: serde_json::from_slice(&read("manifest.json", 32768)?)?,
            wasm: read("tool.wasm", MAX)?,
        };
        pkg.check()?;
        Ok(pkg)
    }
    fn install(&self, base: &Path, update: bool) -> Result<()> {
        self.check()?;
        let dir = base.join("plugins");
        fs::create_dir_all(&dir)?;
        let lock = fs::File::create(base.join(".plugin-install.lock"))?;
        lock.try_lock()?;
        let id = text(&self.manifest, "id");
        let dest = dir.join(id);
        let stage = tempfile::tempdir_in(base)?;
        fs::write(stage.path().join("tool.wasm"), &self.wasm)?;
        fs::write(
            stage.path().join("manifest.json"),
            serde_json::to_vec(&self.manifest)?,
        )?;
        if !update {
            ensure!(!dest.try_exists()?, "Already installed");
            fs::rename(stage.path(), dest)?;
            return Ok(());
        }
        ensure!(!dest.is_symlink(), "Invalid installation");
        let old = plugins::document(&dest.join("manifest.json"))?;
        validate(&old)?;
        ensure!(
            old["id"] == id
                && old["publisher"] == self.manifest["publisher"]
                && semver::Version::parse(text(&old, "version"))?
                    .cmp_precedence(&semver::Version::parse(text(&self.manifest, "version"))?)
                    .is_lt(),
            "Expected a newer version from the same publisher"
        );
        let backup = tempfile::tempdir_in(base)?;
        let previous = backup.path().join("previous");
        fs::rename(&dest, &previous)?;
        if let Err(err) = fs::rename(stage.path(), &dest) {
            if fs::rename(&previous, &dest).is_err() {
                bail!(
                    "Recover previous installation from {}",
                    backup.keep().display()
                )
            }
            return Err(err.into());
        }
        Ok(())
    }
}
const SOURCE: &str = r#"static mut DATA: [u8; 65536] = [0; 65536];
#[unsafe(no_mangle)]
pub extern "C" fn buffer() -> *mut u8 { (&raw mut DATA).cast() }
#[unsafe(no_mangle)]
pub extern "C" fn run(len: u32) -> u32 {
    assert!(len <= 65536);
    let bytes = unsafe { std::slice::from_raw_parts_mut(buffer(),len as usize) };
    bytes.make_ascii_uppercase();
    len
}
"#;
fn build(dir: &Path) -> Result<Package> {
    let manifest = plugins::document(&dir.join("manifest.json"))?;
    validate(&manifest)?;
    let tmp = tempfile::tempdir()?;
    let out = tmp.path().join("tool.wasm");
    let status = std::process::Command::new("rustc")
        .args([
            "--edition=2024",
            "--crate-type=cdylib",
            "--target=wasm32-unknown-unknown",
            "-Copt-level=s",
            "-Cstrip=symbols",
        ])
        .arg(dir.join("lib.rs"))
        .arg("-o")
        .arg(&out)
        .status()?;
    ensure!(status.success(), "Build failed");
    let pkg = Package {
        manifest,
        wasm: fs::read(out)?,
    };
    pkg.check()?;
    Ok(pkg)
}
fn write_new(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut file = fs::File::create_new(path)?;
    file.write_all(bytes)?;
    Ok(())
}
fn client() -> Result<(reqwest::Client, String)> {
    let registry = env::var("SHUN_PLUGIN_REGISTRY").unwrap_or_else(|_| publisher::REGISTRY.into());
    let url = reqwest::Url::parse(&registry)?;
    ensure!(
        url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none()
            && (url.scheme() == "https" || preview::local_origin(&registry).is_ok()),
        "Expected HTTPS or a local test registry"
    );
    Ok((
        reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(60))
            .build()?,
        registry.trim_end_matches('/').into(),
    ))
}
pub async fn cli(args: &[String]) -> Result<()> {
    let arg = |i: usize| {
        args.get(i)
            .map(String::as_str)
            .context("Missing plugin argument")
    };
    let cmd = arg(0)?;
    match cmd {
        "list" => {
            for (m, _) in plugins::packages()? {
                println!(
                    "{} {} {}",
                    m["id"],
                    m["version"],
                    if m["enabled"] == true {
                        "enabled"
                    } else {
                        "disabled"
                    }
                )
            }
        }
        "init" => {
            let id = arg(1)?;
            ensure!(valid_id(id), "Choose a lowercase hyphenated plugin ID");
            let m = json!({"schemaVersion":1,"id":id,"name":id,"description":"Convert ASCII letters to uppercase.","version":"0.1.0","publisher":arg(2)?,"permissions":[],"contributes":{},"wasm":{"abi":ABI,"entry":"tool.wasm"}});
            validate(&m)?;
            fs::create_dir(id)?;
            fs::write(
                Path::new(id).join("manifest.json"),
                serde_json::to_vec_pretty(&m)?,
            )?;
            fs::write(Path::new(id).join("lib.rs"), SOURCE)?;
        }
        "check" | "pack" | "test" => {
            let pkg = build(Path::new(arg(1)?))?;
            if cmd == "test" {
                println!("{}", invoke(&pkg.wasm, arg(2)?)?);
                return Ok(());
            }
            let bytes = pkg.pack()?;
            Package::read(&bytes)?;
            if cmd == "pack" {
                write_new(Path::new(arg(2)?), &bytes)?;
            }
            println!("{}", digest(&bytes));
        }
        "install" | "update" | "publish" => {
            let path = Path::new(arg(1)?);
            ensure!(
                path.metadata()?.len() <= (MAX + 65536) as u64,
                "Archive too large"
            );
            let bytes = fs::read(path)?;
            let pkg = Package::read(&bytes)?;
            let id = text(&pkg.manifest, "id");
            if cmd == "publish" {
                let (http, base) = client()?;
                let form = reqwest::multipart::Form::new()
                    .part(
                        "archive",
                        reqwest::multipart::Part::bytes(bytes)
                            .file_name(format!("{id}.shunplugin"))
                            .mime_str("application/octet-stream")?,
                    )
                    .text("publisher", text(&pkg.manifest, "publisher").to_owned())
                    .text("state", "review");
                let mut request = http
                    .post(format!("{base}/v1/publish"))
                    .multipart(form)
                    .build()?;
                if let Ok(token) = env::var("SHUN_PLUGIN_OPERATOR_TOKEN") {
                    request
                        .headers_mut()
                        .insert("Authorization", format!("Bearer {token}").parse()?);
                } else {
                    ensure!(
                        base == publisher::REGISTRY,
                        "A custom registry needs its own credentials"
                    );
                    use http_body_util::BodyExt;
                    let bytes = request
                        .body_mut()
                        .take()
                        .context("Missing submission")?
                        .collect()
                        .await?
                        .to_bytes();
                    let auth = publisher::authorization("POST", "/v1/publish", &bytes)?;
                    request.headers_mut().insert("Authorization", auth.parse()?);
                    *request.body_mut() = Some(bytes.into());
                }
                let r = http.execute(request).await?;
                ensure!(
                    r.status().is_success(),
                    "Submission failed ({})",
                    r.status()
                );
                println!("Submitted {id} for review")
            } else {
                ensure!(!plugins::roots()?[0].join(id).exists(), "Reserved ID");
                pkg.install(&data(), cmd == "update")?;
                println!("Installed {id}")
            }
        }
        "download" => {
            let id = arg(1)?;
            let version = arg(2)?;
            ensure!(valid_id(id), "Invalid ID");
            semver::Version::parse(version)?;
            let (http, base) = client()?;
            let mut r = http
                .get(format!(
                    "{base}/v1/plugins/{id}/versions/{version}/download"
                ))
                .send()
                .await?
                .error_for_status()?;
            let mut bytes = vec![];
            while let Some(chunk) = r.chunk().await? {
                ensure!(
                    bytes.len() + chunk.len() <= MAX + 65536,
                    "Archive too large"
                );
                bytes.extend_from_slice(&chunk)
            }
            ensure!(digest(&bytes) == arg(3)?, "Digest mismatch");
            let pkg = Package::read(&bytes)?;
            ensure!(
                pkg.manifest["id"] == id && pkg.manifest["version"] == version,
                "Unexpected package"
            );
            write_new(Path::new(arg(4)?), &bytes)?;
        }
        "run" => println!("{}", call(&name(arg(1)?), arg(2)?)?),
        "uninstall" => {
            let id = arg(1)?;
            ensure!(valid_id(id), "Invalid ID");
            let base = data();
            let lock = fs::File::create(base.join(".plugin-install.lock"))?;
            lock.try_lock()?;
            let dir = base.join("plugins").join(id);
            let m = plugins::document(&dir.join("manifest.json"))?;
            validate(&m)?;
            ensure!(m["id"] == id && !dir.is_symlink(), "Invalid installation");
            let removed = tempfile::tempdir_in(&base)?;
            fs::rename(dir, removed.path().join(id))?;
        }
        _ => bail!(
            "Use plugin init, check, test, pack, install, run, update, list, publish, download or uninstall"
        ),
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_reserved_names_and_untrusted_modules() {
        for id in [
            "git-workbench",
            "browser-preview",
            "../bad",
            "a/b",
            "shun-private",
            "-",
        ] {
            assert!(!valid_id(id))
        }
        assert!(invoke(b"bad", "hello").is_err());
        assert!(Package::read(b"invalid").is_err());
    }
}
