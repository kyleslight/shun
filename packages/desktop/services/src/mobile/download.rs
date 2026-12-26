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
    let root = text(task, "workspace").to_owned();
    let input = request.clone();
    tokio::task::spawn_blocking(move || transfer(&root, &input, chunk)).await?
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
            Some("pdf") => "application/pdf",
            Some("png") => "image/png",
            Some("jpeg" | "jpg") => "image/jpeg",
            Some("csv") => "text/csv",
            _ => "application/octet-stream",
        };
        return Ok(
            json!({"path":path,"name":name,"version":version,"size":size,"mimeType":mime,"chunkSize":CHUNK}),
        );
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
        ensure!(part["bytes"].as_u64().unwrap_or_default() > 0, "Empty chunk");
    }
    ensure!(bytes == fs::read(path)?, "File mismatch");
    Ok(())
}
