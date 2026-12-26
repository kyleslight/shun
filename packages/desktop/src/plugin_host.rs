use super::*;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    ffi::{CString, c_char, c_void},
    io::{BufRead, BufReader, Read},
    os::unix::{
        fs::PermissionsExt,
        io::IntoRawFd,
        net::{UnixListener, UnixStream},
    },
};

unsafe extern "C" {
    fn free(ptr: *mut c_void);
    fn shun_preview_url(id: *const c_char) -> *mut c_char;
    fn shun_preview_exists(id: *const c_char) -> bool;
    fn shun_preview_request(fd: i32, body: *const c_char);
    fn shun_preview_mount(
        view: *mut c_void,
        body: *const c_char,
        width: f64,
        device: f64,
        command: *const c_char,
    );
}

pub fn has_page(id: &str) -> bool {
    CString::new(id).is_ok_and(|s| unsafe { shun_preview_exists(s.as_ptr()) })
}
fn serve(events: async_channel::Sender<String>) -> std::io::Result<()> {
    let path = shun_services::preview_socket();
    std::fs::create_dir_all(path.parent().unwrap())?;
    if UnixStream::connect(&path).is_ok() {
        return Ok(());
    }
    if path.exists() {
        std::fs::remove_file(&path)?
    }
    let listener = UnixListener::bind(&path)?;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
    for stream in listener.incoming().flatten() {
        let events = events.clone();
        std::thread::spawn(move || {
            let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(3)));
            let mut line = String::new();
            if BufReader::new((&stream).take(65536))
                .read_line(&mut line)
                .is_ok()
                && line.ends_with('\n')
                && let Ok(body) = CString::new(line)
            {
                let Ok(req) = serde_json::from_slice::<Value>(body.as_bytes()) else {
                    return;
                };
                unsafe { shun_preview_request(stream.into_raw_fd(), body.as_ptr()) }
                if req["url"].is_string() {
                    let _ = events.send_blocking(field(&req, "id"));
                }
            }
        });
    }
    Ok(())
}
impl Desktop {
    pub fn listen_for_preview(cx: &mut Context<Self>) {
        let (events, incoming) = async_channel::bounded(32);
        std::thread::spawn(move || {
            if let Err(err) = serve(events) {
                eprintln!("Preview: {err}")
            }
        });
        cx.spawn(async move |this, cx| {
            while let Ok(id) = incoming.recv().await {
                if this
                    .update(cx, |s, cx| {
                        if s.selected != id || s.personal() {
                            return;
                        }
                        if !s.ui.project.is_object() {
                            s.ui.project = json!({})
                        }
                        s.ui.project["preview"] = json!(true);
                        if !s.preview_presented && s.ui.panel.is_empty() {
                            s.preview_presented=true;
                            s.panel("browser-preview", cx)
                        }
                        s.preview_presented = true;
                        cx.notify()
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
    }
    pub fn mount_plugin(&mut self, w: &Window, cx: &mut Context<Self>) -> f32 {
        let Ok(handle) = HasWindowHandle::window_handle(w) else {
            return 0.;
        };
        let RawWindowHandle::AppKit(h) = handle.as_raw() else {
            return 0.;
        };
        let visible = self.ui.panel == "browser-preview"
            && !self.personal()
            && self.preview.is_none()
            && self.ui.project["preview"] == true;
        let width = if visible {
            let id = CString::new(self.selected.clone()).unwrap();
            let url = unsafe {
                let raw = shun_preview_url(id.as_ptr());
                let u = std::ffi::CStr::from_ptr(raw).to_string_lossy().into_owned();
                free(raw.cast());
                u
            };
            if self.panels.address.is_none() || self.panels.url != url {
                let input = editor(cx, "localhost", false);
                input.update(cx, |q, cx| {
                    q.font_size = 12.;
                    q.set_content(url.clone(), w, cx)
                });
                self.panels.address = Some(input);
                self.panels.url = url;
            }
            let screen = f32::from(w.viewport_size().width);
            if self.panels.full {
                screen
            } else {
                (screen * 0.47).min(1000.)
            }
        } else {
            0.
        };
        let path = self
            .current()
            .map(|t| field(t, "workspace"))
            .unwrap_or_default();
        let body = CString::new(
            json!({"id":self.selected,"debug":self.panels.debug,"rail":if self.panels.full{0.}else{self.rail_width()},"root":shun_services::task_directory(&self.selected,&path)})
                .to_string(),
        )
        .unwrap();
        let cmd = CString::new(std::mem::take(&mut self.panels.navigation)).unwrap_or_default();
        unsafe {
            shun_preview_mount(
                h.ns_view.as_ptr(),
                body.as_ptr(),
                width.into(),
                self.panels.device,
                cmd.as_ptr(),
            )
        };
        width
    }
}

pub fn invalidate_view(w: &Window) {
    if let Ok(handle) = HasWindowHandle::window_handle(w)
        && let RawWindowHandle::AppKit(h) = handle.as_raw()
    {
        unsafe extern "C" {
            fn shun_invalidate_view(view: *mut std::ffi::c_void);
        }
        unsafe { shun_invalidate_view(h.ns_view.as_ptr()) }
    }
}
