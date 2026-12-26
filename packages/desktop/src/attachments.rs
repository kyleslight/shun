use super::*;
use std::{
    io::{Cursor, Write},
    path::PathBuf,
};
use tempfile::TempPath;

pub struct File {
    pub path: String,
    _temporary: Option<TempPath>,
}

#[derive(Default)]
pub struct Files {
    pub items: Vec<File>,
    pub loading: usize,
    import: Option<Task<()>>,
    pub warning: Option<&'static str>,
}

impl Files {
    pub fn sent(&mut self, paths: &Value) {
        self.items.retain(|f| {
            !paths
                .as_array()
                .is_some_and(|a| a.iter().any(|p| p == &f.path))
        });
    }
}

pub enum Source {
    Path(PathBuf),
    Image(Image),
}

impl Source {
    fn prepare(self) -> Result<File, &'static str> {
        let invalid = "Choose a readable, non-empty file.";
        let (path, temp) = match self {
            Self::Path(p) => (p, None),
            Self::Image(image) => {
                let error = "Couldn’t paste this image.";
                let ext = match image.format {
                    ImageFormat::Jpeg => ".jpg",
                    ImageFormat::Gif => ".gif",
                    ImageFormat::Webp => ".webp",
                    ImageFormat::Svg => ".svg",
                    _ => ".png",
                };
                let mut f = tempfile::Builder::new()
                    .prefix("Screenshot-")
                    .suffix(ext)
                    .tempfile()
                    .map_err(|_| error)?;
                if ext == ".png" && image.format != ImageFormat::Png {
                    let decoded = image::ImageReader::new(Cursor::new(image.bytes))
                        .with_guessed_format()
                        .map_err(|_| error)?
                        .decode()
                        .map_err(|_| error)?;
                    decoded
                        .write_to(f.as_file_mut(), image::ImageFormat::Png)
                        .map_err(|_| error)?;
                } else {
                    f.write_all(&image.bytes).map_err(|_| error)?;
                }
                (f.path().to_owned(), Some(f.into_temp_path()))
            }
        };
        let info = path.metadata().map_err(|_| invalid)?;
        if !info.is_file() || info.len() == 0 || std::fs::File::open(&path).is_err() {
            return Err(invalid);
        }
        if info.len() > 20_000_000 {
            return Err("Files must be 20 MB or smaller.");
        }
        Ok(File {
            path: path.into_os_string().into_string().map_err(|_| invalid)?,
            _temporary: temp,
        })
    }
}

// Finder and browsers can offer text alongside the actual files or image.
#[cfg(target_os = "macos")]
fn native_files(board: &objc2_app_kit::NSPasteboard) -> Vec<Source> {
    use objc2_foundation::{NSString, NSURL};
    let Some(items) = board.pasteboardItems() else {
        return vec![];
    };
    let mut sources = vec![];
    for item in items.iter().take(17) {
        if let Some(url) = item
            .stringForType(&NSString::from_str("public.file-url"))
            .and_then(|v| NSURL::URLWithString(&v))
            .filter(|u| u.isFileURL())
            && let Some(path) = url.path()
        {
            sources.push(Source::Path(path.to_string().into()));
            continue;
        }
        for (kind, format) in [
            ("public.png", ImageFormat::Png),
            ("public.jpeg", ImageFormat::Jpeg),
            ("public.tiff", ImageFormat::Tiff),
        ] {
            if let Some(bytes) = item.dataForType(&NSString::from_str(kind)) {
                sources.push(Source::Image(Image::from_bytes(format, bytes.to_vec())));
                break;
            }
        }
    }
    sources
}

enum PasteContent {
    Files(Vec<Source>),
    Text(String),
}
fn clipboard(cx: &App) -> Option<PasteContent> {
    #[cfg(feature = "visual-check")]
    let fixture = visual::PASTE.take();
    #[cfg(not(feature = "visual-check"))]
    let fixture: Option<ClipboardItem> = None;
    #[cfg(target_os = "macos")]
    if fixture.is_none() {
        let native = native_files(&objc2_app_kit::NSPasteboard::generalPasteboard());
        if !native.is_empty() {
            return Some(PasteContent::Files(native));
        }
    }
    let mut sources = vec![];
    let item = fixture.or_else(|| cx.read_from_clipboard())?;
    if item
        .entries
        .iter()
        .all(|e| matches!(e, ClipboardEntry::String(_)))
    {
        return item.text().map(PasteContent::Text);
    }

    for entry in item.entries {
        match entry {
            ClipboardEntry::ExternalPaths(paths) => {
                sources.extend(paths.0.into_iter().map(Source::Path))
            }
            ClipboardEntry::Image(image) => sources.push(Source::Image(image)),
            _ => {}
        }
    }
    Some(PasteContent::Files(sources))
}

impl Desktop {
    pub fn paste_files(&mut self, _: &editor::Paste, w: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        match clipboard(cx) {
            Some(PasteContent::Files(sources)) => self.attach(self.selected.clone(), sources, cx),
            Some(PasteContent::Text(text)) => {
                self.drafts[&self.selected].update(cx, |d, cx| d.paste_text(text, w, cx))
            }
            None => {}
        }
    }
    pub fn attach(&mut self, id: String, sources: Vec<Source>, cx: &mut Context<Self>) {
        let Some(draft) = self.drafts.get(&id).cloned() else {
            return;
        };
        let files = self.ui.files.entry(id).or_default();
        files.loading += 1;
        files.warning = None;
        cx.notify();
        let previous = files.import.take();
        files.import = Some(cx.spawn(async move |this, cx| {
            if let Some(previous) = previous {
                previous.await
            }
            let result = cx
                .background_executor()
                .spawn(async move {
                    sources
                        .into_iter()
                        .take(17)
                        .map(Source::prepare)
                        .collect::<Vec<_>>()
                })
                .await;
            let _ = this.update(cx, |s, cx| {
                // Creating a task rekeys its draft while imports may still be running.
                let Some((id, _)) = s.drafts.iter().find(|(_, d)| **d == draft) else {
                    return;
                };
                let files = s.ui.files.entry(id.clone()).or_default();
                files.loading -= 1;
                for item in result {
                    match item {
                        Err(e) => files.warning = Some(e),
                        Ok(f) if files.items.iter().any(|old| old.path == f.path) => {}
                        Ok(_) if files.items.len() >= 16 => {
                            files.warning = Some("Attach up to 16 files.")
                        }
                        Ok(f) => files.items.push(f),
                    }
                }
                cx.notify()
            });
        }));
    }

    pub fn file_strip(&self, files: &Files, w: &Window, cx: &Context<Self>) -> Div {
        let mut strip = div()
            .flex()
            .flex_col()
            .px(px(12.))
            .pt(px(10.))
            .pb(px(2.))
            .gap(px(4.))
            .flex_none();
        if !files.items.is_empty() {
            let mut row = div()
                .id("draft-files")
                .flex()
                .flex_wrap()
                .items_start()
                .gap(px(8.))
                .w_full()
                .max_h((w.viewport_size().height * 0.4).max(px(112.)))
                .overflow_y_scroll();
            for (i, file) in files.items.iter().enumerate() {
                let path = PathBuf::from(&file.path);
                let ext = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let picture = matches!(
                    ext.as_str(),
                    "png" | "jpeg" | "jpg" | "gif" | "webp" | "bmp" | "tif" | "tiff"
                );
                let mut chip = div().relative().flex_none().flex().items_center();
                if picture {
                    chip = chip
                        .w(px(144.))
                        .h(px(112.))
                        .rounded(px(13.))
                        .overflow_hidden()
                        .bg(rgb(if theme::light() { 0xeeeeee } else { 0x141414 }))
                        .border_1()
                        .border_color(rgb(if theme::light() { 0xd3d3d3 } else { 0x383838 }))
                        .child(
                            div()
                                .id(("draft-preview", i))
                        .on_mouse_down(MouseButton::Right, crate::preview::image_menu(path.clone()))
                                .size_full()
                                .cursor_pointer()
                                .child(
                                    img(path.clone())
                                        .size_full()
                                        .rounded(px(12.))
                                        .object_fit(ObjectFit::Cover),
                                )
                                .on_click(cx.listener(move |s, _, w, cx| {
                                    s.open_preview(path.clone(), cx);
                                    s.panel_focus.focus(w, cx);
                                    cx.notify()
                                })),
                        );
                    #[cfg(feature = "visual-check")]
                    if i == 0 {
                        chip = chip.child(visual::measure(&visual::DRAFT_IMAGE))
                    }
                } else {
                    chip = chip
                        .gap(px(5.))
                        .p(px(4.))
                        .pl(px(9.))
                        .py(px(6.))
                        .rounded(px(10.))
                        .bg(theme::color(0x303030))
                        .child(icon!("file", 15.))
                        .child(
                            div()
                                .max_w(px(180.))
                                .truncate()
                                .text_size(px(12.))
                                .child(chrome::label(&file.path)),
                        );
                }
                let path = file.path.clone();
                let remove = div()
                    .id(("remove-attachment", i))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .occlude()
                    .when(picture, |d| {
                        d.absolute()
                            .right(px(7.))
                            .top(px(7.))
                            .size(px(25.))
                            .bg(rgba(0x2b2b2be8))
                            .shadow(vec![BoxShadow {
                                color: rgba(0x00000088).into(),
                                offset: point(px(0.), px(1.)),
                                blur_radius: px(3.),
                                spread_radius: px(0.),
                                inset: false,
                            }])
                            .hover(|d| d.bg(rgb(0xeeeeee)))
                            .group("remove-picture")
                            .child(
                                div()
                                    .flex()
                                    .group_hover("remove-picture", |d| d.opacity(0.))
                                    .child(icon!("x", 12.).text_color(rgb(0xb9b9b9))),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .inset_0()
                                    .flex()
                                    .justify_center()
                                    .items_center()
                                    .opacity(0.)
                                    .group_hover("remove-picture", |d| d.opacity(1.))
                                    .child(icon!("x", 12.).text_color(rgb(0x242424))),
                            )
                    })
                    .when(!picture, |d| {
                        d.size(px(22.))
                            .hover(|d| d.bg(theme::color(0x454545)))
                            .child(icon!("x", 13.))
                    })
                    .on_click(cx.listener(move |s, _, _, cx| {
                        if !s.pending.contains(&s.selected)
                            && let Some(files) = s.ui.files.get_mut(&s.selected)
                        {
                            files.items.retain(|f| f.path != path);
                            files.warning = None;
                            cx.notify()
                        }
                    }));
                #[cfg(feature = "visual-check")]
                let remove = remove.when(i == 0 && picture, |d| {
                    d.child(visual::measure(&visual::DRAFT_REMOVE))
                });
                row = row.child(chip.child(remove));
            }
            strip = strip.child(row)
        }
        if let Some(message) = files
            .warning
            .or_else(|| (files.loading > 0).then_some("Adding attachments…"))
        {
            let translated = match message {
                "Adding attachments…" => "正在添加附件…",
                "Attach up to 16 files." => "最多添加 16 个附件。",
                "Files must be 20 MB or smaller." => "单个文件不能超过 20 MB。",
                "Couldn’t paste this image." => "无法粘贴这张图片。",
                _ => "请选择可读取的非空文件。",
            };
            strip = strip.child(
                div()
                    .text_size(px(12.))
                    .child(theme::tr(message, translated)),
            )
        }
        strip
    }
}

#[cfg(test)]
mod tests {
    #[cfg(target_os = "macos")]
    use super::{Cursor, native_files};
    use super::{Files, Source, json};

    #[cfg(target_os = "macos")]
    #[test]
    fn private_pasteboard_file_and_screenshot() {
        use objc2_app_kit::NSPasteboard;
        use objc2_foundation::{NSData, NSString};
        let board = NSPasteboard::pasteboardWithUniqueName();
        board.clearContents();
        assert!(board.setString_forType(
            &NSString::from_str("file:///tmp/My%20Note.txt"),
            &NSString::from_str("public.file-url")
        ));
        assert!(
            matches!(native_files(&board).as_slice(),[Source::Path(p)] if p==std::path::Path::new("/tmp/My Note.txt"))
        );
        board.clearContents();
        let mut bytes = Cursor::new(Vec::new());
        image::DynamicImage::new_rgba8(10, 12)
            .write_to(&mut bytes, image::ImageFormat::Tiff)
            .unwrap();
        assert!(board.setData_forType(
            Some(&NSData::with_bytes(&bytes.into_inner())),
            &NSString::from_str("public.tiff")
        ));
        let file = native_files(&board).pop().unwrap().prepare().unwrap();
        assert_eq!(image::image_dimensions(&file.path).unwrap(), (10, 12));
        assert!(file.path.ends_with(".png"));
        board.clearContents();
        assert!(board.setString_forType(
            &NSString::from_str("/tmp/My Note.txt"),
            &NSString::from_str("public.utf8-plain-text")
        ));
        assert!(native_files(&board).is_empty());
        board.clearContents();
    }

    #[test]
    fn sent_files_leave_other_drafts_and_originals_intact() {
        let dir = tempfile::tempdir().unwrap();
        assert!(Source::Path(dir.path().to_owned()).prepare().is_err());
        let path = dir.path().join("test.txt");
        std::fs::write(&path, b"test").unwrap();
        let mut files = Files::default();
        files
            .items
            .push(Source::Path(path.clone()).prepare().unwrap());
        files.sent(&json!(["earlier.txt"]));
        assert_eq!(files.items.len(), 1);
        files.sent(&json!([path]));
        assert!(files.items.is_empty() && path.exists());
    }
}
