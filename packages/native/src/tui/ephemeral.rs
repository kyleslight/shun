use super::*;

// The caller owns the lifetime of this one-shot request. No journal, service
// session, workspace tools, or detached children survive the invoking process.
struct Request {
    provider: V,
    model: String,
}

impl kernel::Host for Request {
    fn emit(&self, _: V) -> Result<()> {
        Ok(())
    }
    fn user(&self, _: &V) -> Result<V> {
        bail!("This request cannot accept follow-ups")
    }
    async fn complete(&self, messages: &[V]) -> Result<V> {
        let answer = provider::complete(
            None,
            &self.provider,
            &self.model,
            messages,
            &json!([]),
            |_| Ok(()),
        )
        .await?;
        ensure!(
            answer["tool_calls"].as_array().is_none_or(Vec::is_empty),
            "This request cannot use tools"
        );
        Ok(answer)
    }
    fn parallel(&self, _: &str) -> bool {
        false
    }
    async fn execute(&self, _: &str, _: &V, _: &mut kernel::Update<'_>) -> Result<String> {
        bail!("Tools unavailable")
    }
    fn checkpoint(&self, _: &str, _: &[V], _: bool) -> Result<Option<V>> {
        Ok(None)
    }
}

fn input(prompt: &str, files: &[String]) -> Result<V> {
    ensure!(files.len() <= 16, "Too many images");
    let mut parts = vec![json!({"type":"text","text":prompt})];
    let mut size = 0;
    for path in files {
        let meta = fs::metadata(path)?;
        size += meta.len();
        ensure!(
            meta.is_file() && size <= 20_000_000,
            "Expected image files up to 20 MB total"
        );
        let bytes = fs::read(path)?;
        let mime = match image::guess_format(&bytes)? {
            image::ImageFormat::Png => "image/png",
            image::ImageFormat::Jpeg => "image/jpeg",
            image::ImageFormat::WebP => "image/webp",
            _ => bail!("Expected a PNG, JPEG or WebP image"),
        };
        parts.push(json!({"type":"image_url","image_url":{"url":format!("data:{mime};base64,{}",B64.encode(bytes))}}));
    }
    Ok(json!({"role":"user","content":parts}))
}

pub(super) async fn run(prompt: &str, files: &[String]) -> Result<()> {
    let config = read(home().join("settings.json"))?;
    let model = text(&config, "model").to_owned();
    let mut p = rows(&config["providers"])
        .find(|p| p["id"] == config["providerId"])
        .context("Choose a model first")?
        .clone();
    if !files.is_empty() {
        ensure!(
            !rows(&p["models"]).any(|m| m["id"] == model && m["vision"] == false),
            "The selected model does not accept images"
        );
    }
    provider::configure(&mut p, &model, &config);
    p["background"] = json!(true);
    let mut messages = vec![input(prompt, files)?];
    kernel::drive(&Request { provider: p, model }, &mut messages, uid()).await?;
    let content = text(messages.last().context("No response")?, "content");
    ensure!(!content.trim().is_empty(), "No response");
    println!("{content}");
    Ok(())
}

#[test]
fn image_input_includes_the_frame_and_no_path() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("private.png");
    image::RgbImage::new(2, 2).save(&path)?;
    let input = input("review", &[path.display().to_string()])?;
    assert_eq!(input["content"][0]["text"], "review");
    assert_eq!(
        input["content"][1]["image_url"]["url"],
        format!("data:image/png;base64,{}", B64.encode(fs::read(path)?))
    );
    assert!(!input.to_string().contains("private.png"));
    Ok(())
}
