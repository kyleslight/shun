use super::*;
use std::io::Write;
#[cfg(target_os = "macos")]
fn vault(op: &str, bytes: &[u8]) -> Result<Vec<u8>> {
    use std::process::{Command, Stdio};
    let mut child = Command::new(std::env::current_exe()?.with_file_name("ShunPairing"))
        .arg(op)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    child
        .stdin
        .take()
        .context("Pairing storage")?
        .write_all(bytes)?;
    let out = child.wait_with_output()?;
    ensure!(out.status.success(), "Cannot open pairing storage");
    Ok(out.stdout)
}
#[cfg(not(target_os = "macos"))]
fn vault(op: &str, bytes: &[u8]) -> Result<Vec<u8>> {
    let path = data().join("devices.key");
    if op == "--seal" && !path.exists() {
        let mut f = tempfile::NamedTempFile::new_in(data())?;
        f.write_all(crypto::token::<32>()?.as_bytes())?;
        f.persist_noclobber(&path)?;
    }
    let raw = B64.decode(fs::read(path)?)?;
    let input = serde_json::from_slice(bytes)?;
    Ok(serde_json::to_vec(&if op == "--seal" {
        crypto::seal(&raw, "devices", &input)?
    } else {
        crypto::open(&raw, "devices", &input)?
    })?)
}
pub struct Store {
    pub state: V,
    path: PathBuf,
}
impl Store {
    pub fn load(host: bool) -> Result<Self> {
        let path = data().join(if host {
            "native-links.bin"
        } else {
            "native-client.bin"
        });
        #[cfg(target_os = "macos")]
        if host && !path.exists() && data().join("remote-links.json").exists() {
            vault("--migrate", &[])?;
        }
        let version = if host { 2 } else { 1 };
        let state: V = if path.exists() {
            serde_json::from_slice(&vault("--open", &fs::read(&path)?)?)?
        } else {
            json!({"version":version,"links":[]})
        };
        ensure!(
            state["version"] == version && state["links"].is_array(),
            "Invalid links"
        );
        Ok(Self { state, path })
    }
    pub fn save(&mut self, v: V) -> Result<()> {
        fs::create_dir_all(data())?;
        let mut f = tempfile::NamedTempFile::new_in(data())?;
        f.write_all(&vault("--seal", &serde_json::to_vec(&v)?)?)?;
        f.as_file().sync_all()?;
        if self.path.exists() {
            fs::copy(&self.path, self.path.with_extension("bin.backup"))?;
        }
        f.persist(&self.path)?;
        self.state = v;
        Ok(())
    }
    pub fn identity(&mut self) -> Result<String> {
        if !self.state["identity"].is_object() {
            let mut v = self.state.clone();
            v["identity"] = crypto::keypair()?;
            self.save(v)?;
        }
        Ok(text(&self.state["identity"], "publicKey").to_owned())
    }
    pub fn update(&mut self, link: &V, remove: bool) -> Result<()> {
        let mut v = self.state.clone();
        let items = v["links"].as_array_mut().context("Missing links")?;
        items.retain(|l| {
            l["id"] != link["id"]
                && (remove
                    || link["mobileIdentityPublicKey"].is_null()
                    || l["mobileIdentityPublicKey"] != link["mobileIdentityPublicKey"])
        });
        if !remove {
            items.push(link.clone())
        }
        self.save(v)
    }
}
