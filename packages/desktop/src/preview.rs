use super::*;
use std::path::PathBuf;

pub struct Preview {
    path: PathBuf,
    vector: Option<ImageSource>,
    drawing: Option<Arc<str>>,
    alternate: Option<PathBuf>,
    natural: (f32, f32),
    backdrop: Option<Arc<RenderImage>>,
    zoom: f32,
    offset: Point<Pixels>,
    drag: Option<Point<Pixels>>,
    opened: Instant,
}
impl Desktop {
    pub fn open_vector(&mut self, source: ImageSource, path: PathBuf, xml: Option<String>, alternate: Option<PathBuf>) {
        self.preview = Some(Preview {
            path,
            alternate,
            drawing: xml.map(Arc::from),
            vector: Some(source),
            natural: (1024., 1024.),
            backdrop: None,
            zoom: 1.,
            offset: Default::default(),
            drag: None,
            opened: Instant::now(),
        });
    }
    pub fn open_preview(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let opened = Instant::now();
        self.preview = Some(Preview {
            path: path.clone(),
            vector: None,
            drawing: None,
            alternate: None,
            natural: (0., 0.),
            backdrop: None,
            zoom: 1.,
            offset: Default::default(),
            drag: None,
            opened,
        });
        cx.spawn(async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let data = std::fs::read(path).ok()?;
                    let picture = image::load_from_memory(&data).ok()?;
                    let mut small = picture.thumbnail(96, 96).blur(4.).to_rgba8();
                    for pixel in small.pixels_mut() {
                        pixel.0.swap(0, 2)
                    }
                    Some((
                        (picture.width() as f32, picture.height() as f32),
                        Arc::new(RenderImage::new([image::Frame::new(small)])),
                    ))
                })
                .await;
            let _ = view.update(cx, |s, cx| {
                if let Some(p) = s.preview.as_mut().filter(|p| p.opened == opened) {
                    if let Some((natural, bg)) = result {
                        p.natural = natural;
                        p.backdrop = Some(bg)
                    } else {
                        p.natural = (-1., -1.)
                    }
                    cx.notify()
                }
            });
        })
        .detach();
    }
}
fn fit((x, y): (f32, f32), width: f32, height: f32) -> (f32, f32) {
    let pad = if width < 700. { 20. } else { 40. };
    let k = 1f32
        .min((width - pad).max(1.) / x)
        .min((height - pad).max(1.) / y);
    ((x * k).floor().max(1.), (y * k).floor().max(1.))
}
impl Preview {
    fn bounds(&self, w: &Window) -> (Point<Pixels>, Size<Pixels>) {
        let viewport = w.viewport_size();
        let (x, y) = fit(self.natural, viewport.width.into(), viewport.height.into());
        let size = size(px(x * self.zoom), px(y * self.zoom));
        let limit = |n: Pixels, d: Pixels| {
            let edge = (-d).max(px(0.));
            n.clamp(-edge, edge)
        };
        let dx = (viewport.width - size.width) / 2.;
        let dy = (viewport.height - size.height) / 2.;
        (
            point(limit(self.offset.x, dx), limit(self.offset.y, dy)),
            size,
        )
    }
    pub fn render(
        &self,
        focus: &FocusHandle,
        w: &mut Window,
        cx: &Context<Desktop>,
    ) -> impl IntoElement {
        let (offset, sz) = self.bounds(w);
        let origin = w.viewport_size().center() - sz.center() + offset;
        let controls_top = if chrome::integrated_caption(w) { chrome::HEADER_HEIGHT + 8. } else { 14. };
        let t = motion::ease(self.opened.elapsed().as_secs_f32() / 0.18);
        if t < 1. {
            w.request_animation_frame()
        }
        div()
            .id("image-preview")
            .absolute()
            .inset_0()
            .occlude()
            .track_focus(focus)
            .overflow_hidden()
            .bg(rgb(0x0c0c0c))
            .opacity(t)
            .when_some(self.backdrop.clone(), |d, b| {
                d.child(
                    img(b)
                        .absolute()
                        .inset_0()
                        .size_full()
                        .object_fit(ObjectFit::Cover)
                        .opacity(0.55),
                )
            })
            .on_scroll(cx.listener(|s, e: &ScrollEvent, w, cx| {
                cx.stop_propagation();
                if let Some(p) = &mut s.preview {
                    let zoom = (p.zoom
                        * (f32::from(e.delta.pixel_delta(px(16.)).y) * 0.0015).exp())
                    .clamp(1., 8.);
                    let local = e.position - w.viewport_size().center();
                    p.offset = local - (local - p.bounds(w).0) * (zoom / p.zoom);
                    p.zoom = zoom;
                    p.offset = p.bounds(w).0;
                    cx.notify()
                }
            }))
            .on_mouse_move(cx.listener(|s, e: &MouseMoveEvent, w, cx| {
                if let Some(p) = &mut s.preview
                    && e.dragging()
                    && let Some(last) = p.drag
                {
                    p.drag = Some(e.position);
                    p.offset = p.bounds(w).0 + e.position - last;
                    p.offset = p.bounds(w).0;
                    cx.notify()
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|s, _, _, _| {
                    if let Some(p) = &mut s.preview {
                        p.drag = None
                    }
                }),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, _, w, cx| s.close_panel(w, cx)),
            )
            .when(self.natural.0 < 0., |d| {
                d.flex()
                    .items_center()
                    .justify_center()
                    .child(theme::tr("Image unavailable", "无法显示图片"))
            })
            .when(self.natural.0 > 0., |d| {
                d.child(
                    div()
                        .id("image-content")
                        .absolute()
                        .left(origin.x)
                        .when(self.vector.is_none(), |d| d.on_mouse_down(MouseButton::Right, crate::preview::image_menu(self.path.clone())))
                        .top(origin.y)
                        .w(sz.width)
                        .h(sz.height)
                        .when(self.zoom > 1., |d| {
                            d.cursor(if self.drag.is_some() {
                                CursorStyle::ClosedHand
                            } else {
                                CursorStyle::OpenHand
                            })
                        })
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|s, e: &MouseDownEvent, _, cx| {
                                cx.stop_propagation();
                                if let Some(p) = &mut s.preview {
                                    if e.click_count == 2 {
                                        p.zoom = 1.;
                                        p.offset = Default::default();
                                        p.drag = None
                                    } else if p.zoom > 1. {
                                        p.drag = Some(e.position)
                                    }
                                    cx.notify()
                                }
                            }),
                        )
                        .child(
                            img(self.vector.clone().unwrap_or_else(|| self.path.clone().into()))
                                .w(sz.width)
                                .h(sz.height)
                                .object_fit(ObjectFit::Contain),
                        ),
                )
            })
            .children(std::iter::once(self.path.clone()).chain(self.alternate.clone()).enumerate().map(|(i, path)| {
                let drawing = self.drawing.clone();
                let paired = self.alternate.is_some();
                div().id(("download-image", i)).absolute().top(px(controls_top)).right(px(54. + 78. * i as f32))
                    .h(px(32.)).w(px(if paired { 70. } else { 32. })).rounded(px(10.)).flex().items_center().justify_center()
                    .bg(rgba(0x00000059)).cursor_pointer().hover(|d| d.bg(rgba(0xffffff26)))
                    .child(icon!("download", 16.).text_color(rgb(0xf3f3f3)))
                    .when(paired, |d| d.gap(px(6.)).text_color(rgb(0xf3f3f3)).text_size(px(12.)).child(if i == 0 { "SVG" } else { "PNG" }))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(move |_, window, cx| {
                        match save_image(&path, drawing.as_deref()) {
                            Ok(saved) => cx.reveal_path(&saved),
                            Err(_) => {
                                let _ = window.prompt(PromptLevel::Warning, theme::tr("Could not save the image in Downloads.", "无法将图片保存到下载文件夹。"), None, &[theme::tr("OK", "好")], cx);
                            }
                        }
                    })
            }))
            .child(
                div()
                    .absolute()
                    .top(px(controls_top))
                    .right(px(14.))
                    .size(px(32.))
                    .rounded(px(10.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(rgba(0x00000059))
                    .cursor_pointer()
                    .hover(|d| d.bg(rgba(0xffffff26)))
                    .child(icon!("x", 15.).text_color(rgb(0xf3f3f3))),
            )
    }
}
fn save_image(path: &std::path::Path, drawing: Option<&str>) -> std::io::Result<PathBuf> {
    use std::io::Write;
    let dir = std::env::home_dir().ok_or(std::io::ErrorKind::NotFound)?.join("Downloads");
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Illustration");
    let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("svg");
    let mut file = tempfile::NamedTempFile::new_in(&dir)?;
    if let Some(xml) = drawing {
        file.write_all(xml.as_bytes())?;
    } else {
        std::io::copy(&mut std::fs::File::open(path)?, &mut file)?;
    }
    for n in 0..1000 {
        let name = if n == 0 { format!("{stem}.{ext}") } else { format!("{stem} ({n}).{ext}") };
        let target = dir.join(name);
        match file.persist_noclobber(&target) {
            Ok(_) => return Ok(target),
            Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => file = e.file,
            Err(e) => return Err(e.error),
        }
    }
    Err(std::io::ErrorKind::AlreadyExists.into())
}

#[::core::prelude::v1::test]
fn preview_preserves_small_images_and_fits_both_axes() {
    assert_eq!(fit((214., 360.), 1440., 920.), (214., 360.));
    assert_eq!(fit((1000., 2000.), 1440., 920.), (440., 880.));
    assert_eq!(fit((2800., 1000.), 1440., 920.), (1400., 500.));
}

pub fn image_menu(path: PathBuf) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) {
    move |_, _, cx| {
        cx.stop_propagation();
        #[cfg(target_os = "macos")]
        if let Ok(path) = std::ffi::CString::new(path.as_os_str().as_encoded_bytes()) {
            unsafe extern "C" {
                fn shun_image_menu(path: *const std::ffi::c_char, chinese: i32);
            }
            unsafe { shun_image_menu(path.as_ptr(), i32::from(theme::chinese())) }
        }
        #[cfg(not(target_os = "macos"))]
        cx.reveal_path(&path);
    }
}
