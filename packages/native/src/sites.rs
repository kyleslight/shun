use super::*;
use publisher::digest;
use std::collections::BTreeMap;
const ENDPOINT: &str = "https://sites-api.shunagent.site";
fn enabled() -> bool {
    plugins::packages()
        .is_ok_and(|items| plugins::permits(&items, "sites", "sites.manage", "workspace.read"))
}
pub fn register(tools: &mut Vec<V>, packages: &[(V, PathBuf)]) {
    if !plugins::permits(packages, "sites", "sites.manage", "workspace.read") {
        return;
    }
    let fields = json!({"name":{"type":"string","minLength":2,"maxLength":40},"path":{"type":"string","maxLength":1024},"title":{"type":"string","maxLength":120},"visibility":{"type":"string","enum":["public","password","off"]},"password":{"type":"string","maxLength":200},"take_over":{"type":"boolean","description":"Only for an explicitly requested replacement."}});
    for (name, desc, keys, required) in [
        (
            "sites_list",
            "List this publisher's sites and their live URLs.",
            vec![],
            vec![],
        ),
        (
            "sites_publish",
            "Publish a built static folder only when the user requests publication. Omit path to discover build folders without publishing. Use a requested name only.",
            vec![
                "path",
                "title",
                "visibility",
                "name",
                "password",
                "take_over",
            ],
            vec![],
        ),
        (
            "sites_access",
            "Change visibility on request. Use off to pause a site.",
            vec!["name", "visibility", "password"],
            vec!["name", "visibility"],
        ),
        (
            "sites_delete",
            "Permanently delete a site only on explicit request.",
            vec!["name"],
            vec!["name"],
        ),
    ] {
        let mut props = json!({});
        for k in keys {
            props[k] = fields[k].clone()
        }
        tools.push(json!({"type":"function","function":{"name":name,"description":desc,"parameters":{"type":"object","properties":props,"required":required,"additionalProperties":false}}}))
    }
}
async fn api(method: &str, path: &str, body: V) -> Result<V> {
    let bytes = if body.is_null() {
        vec![]
    } else {
        serde_json::to_vec(&body)?
    };
    let auth = publisher::authorization(method, path, &bytes)?;
    let http = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(120))
        .build()?;
    let mut req = http
        .request(method.parse()?, format!("{ENDPOINT}{path}"))
        .header("Authorization", auth);
    if !bytes.is_empty() {
        req = req.header("Content-Type", "application/json").body(bytes)
    }
    let res = req
        .send()
        .await
        .map_err(|_| anyhow::anyhow!("Could not reach Shun Sites"))?;
    ensure!(
        res.status().is_success(),
        "Sites request failed ({})",
        res.status()
    );
    Ok(res
        .json()
        .await
        .map_err(|_| anyhow::anyhow!("Invalid Sites response"))?)
}
fn site_name(name: &str) -> Result<&str> {
    ensure!(
        (2..=40).contains(&name.len())
            && !name.starts_with('-')
            && !name.ends_with('-')
            && name
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-'),
        "Invalid site name"
    );
    Ok(name)
}
fn candidates(root: &Path) -> Result<V> {
    let mut names = vec![];
    for d in fs::read_dir(root)?.flatten() {
        let name = d.file_name().to_string_lossy().into_owned();
        if !name.starts_with('.')
            && name != "node_modules"
            && d.file_type()?.is_dir()
            && d.path().join("index.html").is_file()
        {
            names.push(name)
        }
    }
    if root.join(".output/public/index.html").is_file() {
        names.push(".output/public".into())
    }
    let order = [
        "dist",
        "build",
        "out",
        "_site",
        "public",
        ".output/public",
        "storybook-static",
        "site",
        "www",
    ];
    names.sort_by_key(|n| order.iter().position(|s| s == n).unwrap_or(order.len()));
    let manifest = store::read(root.join("package.json")).unwrap_or_default();
    let build = ["build", "generate", "export"]
        .into_iter()
        .find(|s| manifest["scripts"][s].is_string())
        .unwrap_or("");
    Ok(json!({"candidates":names,"buildScript":build}))
}
fn plan(root: &Path) -> Result<BTreeMap<String, Vec<u8>>> {
    let mut dirs = vec![root.to_owned()];
    let mut files = BTreeMap::new();
    let mut size = 0;
    while let Some(dir) = dirs.pop() {
        for item in fs::read_dir(dir)? {
            let item = item?;
            let ty = item.file_type()?;
            let path = item.path();
            let name = item.file_name();
            if ty.is_symlink() || name == ".DS_Store" || name == "node_modules" || name == ".git" {
                continue;
            }
            if ty.is_dir() {
                dirs.push(path);
                continue;
            }
            if !ty.is_file() {
                continue;
            }
            ensure!(
                files.len() < 5000 && item.metadata()?.len() <= 25 << 20,
                "Sites accepts up to 5000 files of at most 25 MiB each"
            );
            let key = path
                .strip_prefix(root)?
                .to_str()
                .context("Invalid site filename")?
                .replace('\\', "/");
            let bytes = fs::read(path)?;
            size += bytes.len();
            ensure!(
                size <= 200 << 20 && bytes.len() <= 25 << 20,
                "Site exceeds upload limits"
            );
            files.insert(key, bytes);
        }
    }
    ensure!(
        files.contains_key("index.html"),
        "Choose a built folder with index.html"
    );
    Ok(files)
}
async fn publish(cwd: &Path, a: &V) -> Result<V> {
    let root = plugins::inside(cwd, text(a, "path"))?;
    let project_root = root
        .ancestors()
        .take(6)
        .find(|p| p.join(".git").exists() || p.join("package.json").exists())
        .unwrap_or(&root);
    let project = digest(project_root.to_string_lossy().as_bytes());
    let take = a["take_over"] == true;
    let suggested = root
        .ancestors()
        .take_while(|p| p.starts_with(cwd))
        .filter_map(|p| p.file_name()?.to_str())
        .find(|s| {
            !matches!(
                *s,
                "dist"
                    | "out"
                    | "build"
                    | "public"
                    | "_site"
                    | "output"
                    | "storybook-static"
                    | "html"
                    | "htdocs"
                    | "web"
                    | "static"
                    | "site"
            )
        })
        .unwrap_or("");
    let suggest = suggested
        .to_ascii_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    let mut request = json!({"project":project,"takeOver":take});
    if !suggest.is_empty() {
        request["suggest"] = json!(
            suggest
                .chars()
                .take(40)
                .collect::<String>()
                .trim_matches('-')
        )
    }
    if let Some(n) = a["name"].as_str() {
        request["name"] = json!(site_name(n)?)
    }
    let files = tokio::task::spawn_blocking(move || plan(&root)).await??;
    let resolved = api("POST", "/__api/resolve", request).await?;
    let name = site_name(text(&resolved, "name"))?;
    let path = format!("/__api/sites/{name}");
    let prev = &resolved["manifest"];
    let mut manifest = json!({});
    let mut changed = vec![];
    for (key, bytes) in &files {
        let hash = digest(bytes);
        manifest[key] = json!({"hash":hash,"size":bytes.len()});
        if prev[key]["hash"] != hash {
            changed.push(key)
        }
    }
    let removed: Vec<_> = prev
        .as_object()
        .into_iter()
        .flat_map(|obj| obj.keys())
        .filter(|k| !files.contains_key(*k))
        .collect();
    let mut chunks = changed.iter().peekable();
    while chunks.peek().is_some() {
        let mut size = 0;
        let mut batch = vec![];
        while let Some(&&k) = chunks.peek() {
            let bytes = &files[k];
            if size > 0 && size + bytes.len() > 6 << 20 {
                break;
            }
            size += bytes.len();
            batch.push(json!({"path":k,"hash":manifest[k]["hash"],"base64":B64.encode(bytes)}));
            chunks.next();
        }
        api(
            "PUT",
            &format!("{path}/assets"),
            json!({"project":project,"takeOver":take,"files":batch}),
        )
        .await?;
    }
    let mut body = json!({"manifest":manifest,"project":project,"takeOver":take,"removed":removed});
    for key in ["title", "visibility", "password"] {
        if a.get(key).is_some() {
            body[key] = a[key].clone()
        }
    }
    let mut result = api("POST", &path, body).await?;
    ensure!(result["site"].is_object(), "Missing published site");
    result["uploaded"] = json!(changed.len());
    result["unchanged"] = json!(files.len() - changed.len());
    result["removed"] = json!(removed.len());
    Ok(result)
}
pub async fn execute(cwd: &Path, tool: &str, a: &V) -> Result<String> {
    ensure!(enabled(), "Sites is disabled");
    let result = match tool {
        "sites_publish" if text(a, "path").is_empty() => candidates(cwd)?,
        "sites_publish" => publish(cwd, a).await?,
        "sites_list" => api("GET", "/__api/state", V::Null).await?,
        "sites_access" => {
            let mut body = json!({"visibility":a["visibility"]});
            if a["password"].is_string() {
                body["password"] = a["password"].clone()
            }
            api(
                "POST",
                &format!("/__api/sites/{}/visibility", site_name(text(a, "name"))?),
                body,
            )
            .await?
        }
        "sites_delete" => {
            api(
                "DELETE",
                &format!("/__api/sites/{}", site_name(text(a, "name"))?),
                json!({}),
            )
            .await?
        }
        _ => bail!("Unknown Sites tool"),
    };
    Ok(result.to_string())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn plans_only_built_files() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        let dir = root.join("dist");
        fs::create_dir_all(dir.join(".git"))?;
        fs::write(dir.join(".git/config"), "private")?;
        assert!(plan(&dir).is_err());
        fs::write(dir.join("index.html"), "ok")?;
        #[cfg(unix)]
        std::os::unix::fs::symlink(dir.join("index.html"), dir.join("link"))?;
        assert_eq!(plan(&dir)?.len(), 1);
        assert_eq!(candidates(root)?["candidates"], json!(["dist"]));
        assert!(site_name("../test").is_err());
        Ok(())
    }
}
