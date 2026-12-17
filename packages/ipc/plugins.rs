use super::*;
fn rows(v: &V) -> impl Iterator<Item = &V> {
    v.as_array().into_iter().flatten()
}
pub fn roots() -> Result<[PathBuf; 2]> {
    Ok([resources()?.join("plugins"), data().join("plugins")])
}
pub fn document(path: &Path) -> Result<V> {
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}
pub fn packages() -> Result<Vec<(V, PathBuf)>> {
    let state = data().join("state.json");
    let settings = if state.exists() {
        // Read only when the saved preferences change. Manifests remain live.
        static PREFS: std::sync::Mutex<Option<(PathBuf, std::time::SystemTime, u64, V)>> =
            std::sync::Mutex::new(None);
        let meta = fs::metadata(&state)?;
        let modified = meta.modified()?;
        let mut cache = PREFS.lock().unwrap();
        if let Some((path, at, size, value)) = &*cache
            && path == &state
            && *at == modified
            && *size == meta.len()
        {
            value.clone()
        } else {
            let value = document(&state)?["settings"]["plugins"].take();
            *cache = Some((state, modified, meta.len(), value.clone()));
            value
        }
    } else {
        V::Null
    };
    scan(roots()?, &settings)
}
fn scan(roots: [PathBuf; 2], settings: &V) -> Result<Vec<(V, PathBuf)>> {
    let mut entries = vec![];
    for (index, dir) in roots.into_iter().enumerate() {
        if !dir.exists() {
            continue;
        }
        for item in fs::read_dir(dir)?.flatten() {
            if !item.file_type()?.is_dir() {
                continue;
            }
            let Ok(mut m) = inside(&item.path(), "manifest.json").and_then(|path| document(&path))
            else {
                continue;
            };
            let id = text(&m, "id");
            if m["schemaVersion"] != 1
                || !safe(id)
                || id != item.file_name().to_string_lossy()
                || entries.iter().any(|(v, _): &(V, PathBuf)| v["id"] == id)
            {
                continue;
            }
            let required = index == 0 && m["distribution"] == "required";
            let local_tool = index == 1
                && m["wasm"]["abi"] == "shun-text-v1"
                && m["permissions"] == json!([])
                && m["contributes"] == json!({})
                && m.get("distribution").is_none()
                && inside(&item.path(), "tool.wasm").is_ok_and(|p| p.is_file());
            let cfg = rows(settings).find(|v| v["id"] == id);
            let granted = required
                || local_tool
                || cfg.is_some_and(|v| {
                    rows(&m["permissions"]).all(|p| rows(&v["permissions"]).any(|s| s == &p["id"]))
                });
            m["skillSettings"] = cfg.map(|v| v["skills"].clone()).unwrap_or_default();
            m["installed"] = json!(required || local_tool || cfg.is_some());
            m["enabled"] = json!(granted && cfg.is_none_or(|v| v["enabled"] != false));
            entries.push((m, item.path()));
        }
    }
    Ok(entries)
}
pub fn permits(items: &[(V, PathBuf)], id: &str, view: &str, permission: &str) -> bool {
    items.iter().any(|(m, dir)| {
        m["id"] == id
            && m["enabled"] == true
            && rows(&m["permissions"]).any(|p| p["id"] == permission)
            && rows(&m["contributes"]["views"]).any(|v| {
                v["id"] == view && inside(dir, text(v, "entry")).is_ok_and(|p| p.is_file())
            })
    })
}
pub fn inside(root: &Path, path: &str) -> Result<PathBuf> {
    let root = root.canonicalize()?;
    let p = root.join(path).canonicalize()?;
    ensure!(p.starts_with(&root), "Outside workspace");
    Ok(p)
}

pub fn preview(items: &[(V, PathBuf)]) -> bool {
    permits(
        items,
        "browser-preview",
        "browser-preview.main",
        "workspace.fullscreen",
    )
}

#[cfg(test)]
mod plugin_tests {
    use super::*;
    #[test]
    fn preview_tracks_live_assets_and_grants() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let roots = [tmp.path().join("builtin"), tmp.path().join("user")];
        let dir = roots[0].join("browser-preview");
        fs::create_dir_all(dir.join("ui"))?;
        let manifest = include_str!("../../resources/plugins/browser-preview/manifest.json");
        fs::write(dir.join("manifest.json"), manifest)?;
        let scan_now = |settings: V| scan(roots.clone(), &settings).map(|v| preview(&v));
        assert!(!scan_now(V::Null)?);
        fs::write(dir.join("ui/index.html"), "ready")?;
        assert!(scan_now(V::Null)?);
        assert!(!scan_now(
            json!([{"id":"browser-preview","enabled":false}])
        )?);
        fs::write(
            dir.join("manifest.json"),
            manifest.replace("ui/index.html", "ui/new.html"),
        )?;
        assert!(!scan_now(V::Null)?);
        fs::write(dir.join("ui/new.html"), "ready")?;
        assert!(scan_now(V::Null)?);
        fs::remove_dir_all(&dir)?;
        assert!(!scan_now(V::Null)?);
        Ok(())
    }
}
