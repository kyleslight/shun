use super::*;
use image::{ImageReader, codecs::jpeg::JpegEncoder};

pub fn content(task: &str, key: &str) -> Option<PathBuf> {
    if !safe(task) || !safe(key) {
        return None;
    }
    [home(), data(), root().join("service")]
        .into_iter()
        .map(|dir| dir.join("attachments").join(task).join(key).join("content"))
        .find(|file| file.is_file())
}

pub fn dimensions(path: &Path) -> Option<(u32, u32)> {
    ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?
        .into_dimensions()
        .ok()
}

pub fn preview(path: &Path, task: &str, key: &str) -> Result<V> {
    let meta: V = serde_json::from_slice(&fs::read(path.with_file_name("metadata.json"))?)?;
    ensure!(
        meta["id"] == key && meta["taskId"] == task && meta["kind"] == "image",
        "Unknown image"
    );
    ensure!(path.metadata()?.len() <= 20_000_000, "Image too large");
    let (w, h) = dimensions(path).context("Invalid image")?;
    ensure!(
        w > 0 && h > 0 && u64::from(w) * u64::from(h) <= 50_000_000,
        "Image too large"
    );
    // Allow for both the JSON payload and encrypted envelope base64 expansion.
    const LIMIT: usize = 420_000;
    let bytes = fs::read(path)?;
    if bytes.len() <= LIMIT && matches!(text(&meta, "mimeType"), "image/jpeg" | "image/png") {
        return Ok(
            json!({"mimeType":meta["mimeType"],"width":w,"height":h,"data":STANDARD.encode(bytes)}),
        );
    }
    let mut img = image::load_from_memory(&bytes)?;
    for edge in [1600, 1120, 768, 512, 320] {
        if img.width().max(img.height()) > edge {
            img = img.thumbnail(edge, edge);
        }
        let mut out = Vec::new();
        JpegEncoder::new_with_quality(&mut out, 85).encode_image(&img.to_rgb8())?;
        if out.len() <= LIMIT {
            return Ok(
                json!({"mimeType":"image/jpeg","width":img.width(),"height":img.height(),"data":STANDARD.encode(out)}),
            );
        }
    }
    bail!("Image preview too large")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_portrait_fits_remote_envelope_and_stays_task_scoped() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("content");
        let mut img = image::RgbImage::new(900, 1800);
        let mut state = 42u32;
        for byte in img.as_mut() {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            *byte = (state >> 24) as u8;
        }
        img.save_with_format(&path, image::ImageFormat::Png)?;
        fs::write(
            dir.path().join("metadata.json"),
            json!({"id":"a","taskId":"t","kind":"image","mimeType":"image/png"}).to_string(),
        )?;
        assert!(preview(&path, "other", "a").is_err());
        assert!(content("..", "a").is_none());
        let data = preview(&path, "t", "a")?;
        let image = image::load_from_memory(&STANDARD.decode(text(&data, "data"))?)?;
        assert!(data.to_string().len() * 4 / 3 + 4096 < 900 * 1024);
        assert_eq!(image.width() * 2, image.height());
        assert_eq!(dimensions(&path), Some((900, 1800)));
        Ok(())
    }
}
