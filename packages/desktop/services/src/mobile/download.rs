use super::*;
use std::io::{Read, Seek, SeekFrom};

const CHUNK: usize = 48 * 1024;

// Resolve both metadata and chunk reads against the owning task, including
// results relayed into a different conversation. Never default to the cwd.
pub(super) async fn read(request: &V, chunk: bool) -> Result<V> {
    let tasks = call("task.list", json!({"includeArchived":true})).await?;
    let task = rows(&tasks)
        .find(|task| task["id"] == request["taskId"])
        .context("Unknown task")?;
    let task = task.clone();
    let input = request.clone();
    tokio::task::spawn_blocking(move || task_transfer(&task, &input, chunk)).await?
}

fn task_transfer(task: &V, input: &V, chunk: bool) -> Result<V> {
    let root = crate::task_directory(text(task, "id"), text(task, "workspace"));
    let path = Path::new(text(input, "path"));
    if path.is_absolute() && !path.starts_with(&root) {
        // A standalone task may have delivered a new file directly on the desktop.
        // Grant only that exact output, never its containing directory.
        let record = &task["assistantReport"];
        let report = &record["report"];
        let desktop = std::env::home_dir()
            .context("Missing home")?
            .join("Desktop");
        ensure!(
            path.parent() == Some(desktop.as_path())
                && path.canonicalize()? == path
                && report["status"] == "completed"
                && (rows(&report["files"]).any(|f| *f == input["path"])
                    || display::reported_documents(text(report, "summary"))
                        .iter()
                        .any(|f| Path::new(f) == path)),
            "Unknown document"
        );
        let meta = path.metadata()?;
        let created = meta
            .created()?
            .duration_since(std::time::UNIX_EPOCH)?
            .as_millis() as u64;
        let modified = meta
            .modified()?
            .duration_since(std::time::UNIX_EPOCH)?
            .as_millis() as u64;
        ensure!(
            created >= task["createdAt"].as_u64().context("Unknown task date")?
                && created.max(modified)
                    <= record["reportedAt"]
                        .as_u64()
                        .context("Unknown report date")?,
            "Document changed"
        );
        return serve(text(input, "path"), input, chunk);
    }
    serve(root.to_str().context("Invalid workspace")?, input, chunk)
}

fn media_copy(path: &Path, version: &str, generate: bool) -> Result<Option<PathBuf>> {
    let ext = path
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    let format = match ext.as_str() {
        "jpg" | "jpeg" | "png" | "webp" => "jpg",
        "mp4" | "mov" | "m4v" | "webm" => "mp4",
        "wav" | "mp3" | "aac" | "m4a" | "flac" | "ogg" => "m4a",
        _ => return Ok(None),
    };
    let size = path.metadata()?.len();
    if size < 128 * 1024 {
        return Ok(None);
    }
    let key = format!("{}:{version}", path.display());
    let digest = ring::digest::digest(&ring::digest::SHA256, key.as_bytes());
    let id: String = digest.as_ref().iter().map(|b| format!("{b:02x}")).collect();
    let cache = home().join("previews").join("mobile");
    let dest = cache.join(format!("{id}.{format}"));
    if !dest.is_file() && generate {
        fs::create_dir_all(&cache)?;
        // Only generated previews live here. Expire old copies on demand.
        for entry in fs::read_dir(&cache)?.flatten() {
            if entry
                .file_name()
                .to_string_lossy()
                .split('.')
                .next()
                .is_some_and(|s| s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit()))
                && entry
                    .metadata()
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.elapsed().ok())
                    .is_some_and(|age| age.as_secs() > 86400)
            {
                let _ = fs::remove_file(entry.path());
            }
        }
        let tmp = tempfile::Builder::new()
            .suffix(&format!(".{format}"))
            .tempfile_in(&cache)?;
        if format == "jpg" {
            let (w, h) = crate::media::dimensions(path).context("Invalid image")?;
            ensure!(u64::from(w) * u64::from(h) <= 50_000_000, "Image too large");
            let mut reader = image::ImageReader::open(path)?
                .with_guessed_format()?
                .into_decoder()?;
            let orientation = image::ImageDecoder::orientation(&mut reader)?;
            let mut img = image::DynamicImage::from_decoder(reader)?;
            img.apply_orientation(orientation);
            if w.max(h) > 1600 {
                img = img.thumbnail(1600, 1600);
            }
            image::codecs::jpeg::JpegEncoder::new_with_quality(tmp.as_file(), 82)
                .encode_image(&img.to_rgb8())?;
        } else {
            let Some(bin) = [
                "/opt/homebrew/bin/ffmpeg",
                "/usr/local/bin/ffmpeg",
                "/usr/bin/ffmpeg",
            ]
            .into_iter()
            .find(|p| Path::new(p).is_file()) else {
                return Ok(None);
            };
            let mut cmd = std::process::Command::new(bin);
            cmd.args([
                "-nostdin",
                "-v",
                "error",
                "-y",
                "-protocol_whitelist",
                "file",
                "-format_whitelist",
                "mov,mp4,m4a,3gp,3g2,mj2,matroska,webm,wav,mp3,aac,flac,ogg",
                "-threads",
                "2",
                "-i",
            ])
            .arg(path)
            .args([
                "-map_metadata",
                "-1",
                "-sn",
                "-dn",
                "-c:a",
                "aac",
                "-b:a",
                "80k",
                "-ac",
                "2",
            ]);
            if format == "mp4" {
                cmd.args(["-vf","scale=w='min(1280,iw)':h='min(720,ih)':force_original_aspect_ratio=decrease:force_divisible_by=2","-c:v","libx264","-preset","veryfast","-threads","2","-crf","28","-pix_fmt","yuv420p","-movflags","+faststart"]);
            } else {
                cmd.arg("-vn");
            }
            let mut child = cmd.arg(tmp.path()).spawn()?;
            let start = std::time::Instant::now();
            loop {
                if let Some(status) = child.try_wait()? {
                    if !status.success() {
                        return Ok(None);
                    }
                    break;
                }
                if start.elapsed().as_secs() >= 15 {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Ok(None);
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        }
        if !(1..size).contains(&tmp.as_file().metadata()?.len()) {
            return Ok(None);
        }
        tmp.persist_noclobber(&dest).or_else(|e| {
            if dest.is_file() {
                fs::File::open(&dest)
            } else {
                Err(e.error)
            }
        })?;
    }
    Ok((dest.is_file() && !dest.is_symlink()).then_some(dest))
}

fn serve(base: &str, input: &V, chunk: bool) -> Result<V> {
    if input["preview"] != true {
        return transfer(base, input, chunk);
    }
    let original = transfer(base, input, false)?;
    let path = Path::new(text(&original, "path"));
    let Some(copy) = media_copy(path, text(&original, "version"), !chunk).unwrap_or(None) else {
        ensure!(
            original["size"].as_u64().unwrap_or_default() <= 8 * 1024 * 1024,
            "No lightweight preview available"
        );
        return if chunk {
            transfer(base, input, true)
        } else {
            Ok(original)
        };
    };
    let mut local = input.clone();
    local["path"] = json!(copy);
    let mut data = transfer(copy.to_str().context("Invalid preview")?, &local, chunk)?;
    if !chunk {
        data["path"] = original["path"].clone();
        data["name"] = json!(
            path.with_extension(copy.extension().unwrap())
                .file_name()
                .unwrap()
                .to_string_lossy()
        );
        data["compressed"] = json!(true);
    }
    Ok(data)
}

fn slide_preview(path: &Path, base: &Path) -> Option<PathBuf> {
    let cache = path.parent()?.join(".shun-previews");
    if !cache.is_dir() || cache.is_symlink() {
        return None;
    }
    let mut file = fs::File::open(path).ok()?;
    let mut hash = ring::digest::Context::new(&ring::digest::SHA256);
    let mut buffer = [0u8; CHUNK];
    loop {
        let bytes = file.read(&mut buffer).ok()?;
        if bytes == 0 {
            break;
        }
        hash.update(&buffer[..bytes]);
    }
    let digest: String = hash
        .finish()
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let pdf = cache.join(format!("{digest}.pdf"));
    if pdf.is_symlink() || !pdf.is_file() || !pdf.canonicalize().ok()?.starts_with(base) {
        return None;
    }
    Some(pdf)
}

fn transfer(workspace: &str, request: &V, chunk: bool) -> Result<V> {
    let base = Path::new(workspace);
    ensure!(base.is_absolute(), "Task has no workspace");
    let base = base.canonicalize()?;
    let path = base.join(text(request, "path")).canonicalize()?;
    ensure!(
        path.starts_with(&base) && path.is_file(),
        "Outside task workspace"
    );
    let mut file = fs::File::open(&path)?;
    let meta = file.metadata()?;
    let size = meta.len();
    let version = format!(
        "{}-{}",
        size,
        meta.modified()?
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos()
    );
    if !chunk {
        let name = path
            .file_name()
            .context("Missing file name")?
            .to_string_lossy();
        let mime = match path
            .extension()
            .unwrap_or_default()
            .to_ascii_lowercase()
            .to_str()
        {
            Some("pptx") => {
                "application/vnd.openxmlformats-officedocument.presentationml.presentation"
            }
            Some("docx") => {
                "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
            }
            Some("xlsx") => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            Some("mp4") => "video/mp4",
            Some("mov") => "video/quicktime",
            Some("m4a") => "audio/mp4",
            Some("mp3") => "audio/mpeg",
            Some("wav") => "audio/wav",
            Some("pdf") => "application/pdf",
            Some("png") => "image/png",
            Some("jpeg" | "jpg") => "image/jpeg",
            Some("csv") => "text/csv",
            _ => "application/octet-stream",
        };
        let mut result = json!({"path":path,"name":name,"version":version,"size":size,"mimeType":mime,"chunkSize":CHUNK});
        if path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("pptx"))
            && let Some(preview) = slide_preview(&path, &base)
        {
            result["slidePreview"] = json!(preview);
        }
        return Ok(result);
    }
    ensure!(request["version"] == version, "File changed");
    let offset = request["offset"].as_u64().context("Missing offset")?;
    let length = request["length"].as_u64().context("Missing length")?;
    ensure!(
        offset <= size && (1..=CHUNK as u64).contains(&length),
        "Invalid range"
    );
    let mut bytes = vec![0; (size - offset).min(length) as usize];
    file.seek(SeekFrom::Start(offset))?;
    file.read_exact(&mut bytes)?;
    ensure!(
        file.metadata()?.modified()? == meta.modified()?,
        "File changed"
    );
    Ok(
        json!({"offset":offset,"bytes":bytes.len(),"data":STANDARD.encode(&bytes),"eof":offset+bytes.len() as u64==size}),
    )
}

#[test]
fn paired_file_chunks_require_same_workspace_and_revision() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().join("task");
    fs::create_dir(&root)?;
    let file = root.join("中文 测试.pptx");
    let bytes = vec![7; CHUNK + 17];
    fs::write(&file, &bytes)?;
    let mut input = json!({"path":file});
    let workspace = root.to_str().unwrap();
    let info = transfer(workspace, &input, false)?;
    assert_eq!(info["name"], "中文 测试.pptx");
    input["version"] = info["version"].clone();
    input["length"] = json!(CHUNK);
    let mut copy = vec![];
    for offset in [0, CHUNK] {
        input["offset"] = json!(offset);
        let response = transfer(workspace, &input, true)?;
        copy.extend(STANDARD.decode(text(&response, "data"))?);
        assert_eq!(response["eof"], offset == CHUNK);
    }
    assert_eq!(bytes, copy);
    fs::write(&file, b"new")?;
    input["offset"] = json!(0);
    assert!(transfer(workspace, &input, true).is_err());
    assert!(transfer("", &input, false).is_err());
    let other = tmp.path().join("private.txt");
    fs::write(&other, "other")?;
    assert!(transfer(workspace, &json!({"path":"../private.txt"}), false).is_err());
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(other, root.join("link"))?;
        assert!(transfer(workspace, &json!({"path":"link"}), false).is_err());
    }
    Ok(())
}

#[tokio::test]
#[ignore = "requires a running paired workspace and a local document"]
async fn paired_document_round_trip() -> Result<()> {
    let path = std::env::var("SHUN_TEST_DOCUMENT")?;
    let mut request = json!({"taskId":std::env::var("SHUN_TEST_TASK")?, "path":path});
    let info = read(&request, false).await?;
    request["version"] = info["version"].clone();
    request["length"] = info["chunkSize"].clone();
    let mut bytes = vec![];
    loop {
        request["offset"] = json!(bytes.len());
        let part = read(&request, true).await?;
        bytes.extend(STANDARD.decode(text(&part, "data"))?);
        if part["eof"] == true {
            break;
        }
        ensure!(
            part["bytes"].as_u64().unwrap_or_default() > 0,
            "Empty chunk"
        );
    }
    ensure!(bytes == fs::read(path)?, "File mismatch");
    Ok(())
}

#[test]
fn preview_follows_the_exact_deck() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let cache = tmp.path().join(".shun-previews");
    fs::create_dir(&cache)?;
    let path = tmp.path().join("测试.PPTX");
    let preview =
        cache.join("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad.pdf");
    fs::write(&path, b"abc")?;
    fs::write(&preview, b"%PDF-")?;
    let info = || transfer(tmp.path().to_str().unwrap(), &json!({"path":path}), false);
    assert_eq!(info()?["slidePreview"], json!(preview.canonicalize()?));
    fs::write(&path, b"def")?;
    assert!(info()?.get("slidePreview").is_none());
    Ok(())
}

#[test]
#[ignore = "requires media fixtures and a local encoder"]
fn media_preview_round_trip() -> Result<()> {
    let root = std::env::var("SHUN_TEST_MEDIA")?;
    for ext in ["png", "wav", "mp4"] {
        let path = Path::new(&root).join(format!("sample.{ext}"));
        let original = fs::read(&path)?;
        let mut request = json!({"path":path,"preview":true});
        let info = serve(&root, &request, false)?;
        println!("{ext} {} -> {}", original.len(), info["size"]);
        ensure!(
            info["compressed"] == true && info["size"].as_u64().unwrap() < original.len() as u64
        );
        request["version"] = info["version"].clone();
        request["length"] = json!(CHUNK);
        let mut bytes = vec![];
        loop {
            request["offset"] = json!(bytes.len());
            let part = serve(&root, &request, true)?;
            bytes.extend(STANDARD.decode(text(&part, "data"))?);
            if part["eof"] == true {
                break;
            }
        }
        ensure!(bytes.len() as u64 == info["size"].as_u64().unwrap());
        fs::write(Path::new(&root).join(format!("preview-{ext}")), bytes)?;
        ensure!(original == fs::read(path)?);
    }
    Ok(())
}
