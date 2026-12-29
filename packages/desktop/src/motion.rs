use super::*;
use std::path::PathBuf;

pub fn ease(t: f32) -> f32 {
    // Invert the x component of the original cubic-bezier(.22,.8,.22,1).
    if t <= 0. || t >= 1. {
        return t.clamp(0., 1.);
    }
    let mut u = t;
    for _ in 0..6 {
        let x = u * (0.66 * (1. - u) + u * u);
        u = (u - (x - t) / (0.66 - 1.32 * u + 3. * u * u)).clamp(0., 1.);
    }
    u * (2.4 + u * (-1.8 + 0.4 * u))
}
pub const MIN_CHAT: f32 = 480.;
pub fn sidebar_limit(viewport: f32, rail: f32) -> f32 {
    (viewport - rail - MIN_CHAT).max(0.)
}

pub fn clamp_width(width: f32) -> f32 {
    width.round().clamp(220., 420.)
}
pub fn default_width(w: &Window) -> f32 {
    if w.viewport_size().width <= px(1000.) {
        220.
    } else {
        264.
    }
}
fn preference() -> Option<PathBuf> {
    #[cfg(not(target_os = "macos"))]
    let base = shun_services::profile_dir();
    #[cfg(target_os = "macos")]
    let base = std::env::var_os("SHUN_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .map(|p| PathBuf::from(p).join("Library/Application Support/Shun Native"))
        })?;
    Some(base.join("sidebar-width"))
}
pub fn restored_width(w: &Window) -> f32 {
    preference()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| s.parse::<f32>().ok())
        .filter(|n| n.is_finite() && *n > 0.)
        .map(clamp_width)
        .unwrap_or_else(|| default_width(w))
}
pub fn save_width(width: f32) {
    if let Some(path) = preference()
        && let Some(parent) = path.parent()
        && std::fs::create_dir_all(parent).is_ok()
    {
        let _ = std::fs::write(path, width.to_string());
    }
}
pub struct Transition {
    start: Instant,
    from: (f32, f32),
}
impl Desktop {
    pub fn toggle_sidebar(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.sidebar {
            let required = px(MIN_CHAT + self.ui.width + self.rail_width());
            if w.viewport_size().width < required {
                w.resize(size(required, w.viewport_size().height));
            }
        }
        let from = self.sidebar_progress();
        self.ui.transition = Some(Transition {
            start: Instant::now(),
            from,
        });
        self.sidebar = !self.sidebar;
        self.ui.divider_hover = false;
        cx.notify()
    }
    fn sidebar_progress(&self) -> (f32, f32) {
        let target = if self.sidebar { 1. } else { 0. };
        if let Some(a) = &self.ui.transition {
            let elapsed = a.start.elapsed().as_secs_f32();
            let interpolate =
                |from: f32, duration: f32| from + (target - from) * ease(elapsed / duration);
            (interpolate(a.from.0, 0.22), interpolate(a.from.1, 0.16))
        } else {
            (target, target)
        }
    }
    pub fn animated_sidebar(&mut self, w: &mut Window, cx: &Context<Self>) -> Option<Div> {
        let (progress, alpha) = self.sidebar_progress();
        if let Some(a) = &self.ui.transition {
            if a.start.elapsed().as_millis() < 220 {
                w.request_animation_frame()
            } else {
                self.ui.transition = None
            }
        }
        if self.ui.transition.is_none() {
            return self.sidebar.then(|| self.sidebar_view(w, cx));
        }
        Some(
            div()
                .h_full()
                .w(px(self.ui.width * progress))
                .flex_none()
                .overflow_hidden()
                .child(
                    self.sidebar_view(w, cx)
                        .h_full()
                        .opacity(alpha)
                        .left(px(-18. * (1. - progress))),
                )
                .when(!self.sidebar, |d| {
                    d.child(div().absolute().inset_0().occlude())
                })
                .relative(),
        )
    }
}
#[cfg(test)]
mod tests {
    use super::{clamp_width, ease};
    #[test]
    fn sidebar_matches_reference_bounds_and_motion() {
        assert_eq!(super::sidebar_limit(429., 0.), 0.);
        assert_eq!(super::sidebar_limit(738., 38.), 220.);
        assert_eq!(super::sidebar_limit(800., 0.), 320.);
        assert_eq!(clamp_width(210.), 220.);
        assert_eq!(clamp_width(500.), 420.);
        assert_eq!(clamp_width(305.6), 306.);
        assert_eq!(ease(0.), 0.);
        assert_eq!(ease(1.), 1.);
        assert!((ease(0.29) - 0.8).abs() < 0.0001);
    }
}

// One pending wake-up per focused field. Repainting another part of the window
// must neither restart the blink cycle nor enqueue more timers.
#[derive(Default)]
pub struct Caret {
    next: Option<Instant>,
    hidden: bool,
    wake: Option<Task<()>>,
}
impl Caret {
    pub fn reset(&mut self) {
        *self = Self::default();
    }
    pub fn visible(&mut self, active: bool, period: u64, w: &Window, cx: &App) -> bool {
        if !active {
            self.reset();
            return false;
        }
        let now = Instant::now();
        if self.next.is_none_or(|at| now >= at) {
            self.hidden = self.next.is_some() && !self.hidden;
            let delay = std::time::Duration::from_millis(period);
            self.next = Some(now + delay);
            let timer = cx.background_executor().timer(delay);
            self.wake = Some(w.spawn(cx, async move |cx| {
                timer.await;
                let _ = cx.update(|w, _| w.refresh());
            }));
        }
        #[cfg(feature = "visual-check")]
        super::visual::CARET.update(|bits| bits | if self.hidden { 1 } else { 2 });
        !self.hidden
    }
}

use ::image::{AnimationDecoder, codecs::webp::WebPDecoder};
use std::{io::Cursor, sync::LazyLock};
struct Sweep {
    frames: Vec<(u64, ::image::RgbaImage)>,
    duration: u64,
    epoch: Instant,
}
impl Sweep {
    fn decode(data: &[u8], light: bool) -> Self {
        let mut duration = 0;
        let frames = WebPDecoder::new(Cursor::new(data))
            .unwrap()
            .into_frames()
            .map(|frame| {
                let frame = frame.unwrap();
                let (n, d) = frame.delay().numer_denom_ms();
                duration += u64::from((n / d).max(1));
                let mut image = frame.into_buffer();
                if light {
                    // The sweep samples only the middle row. Shift the entire
                    // gradient darker without flattening its moving peak.
                    let y = image.height() / 2;
                    for pixel in image.rows_mut().nth(y as usize).unwrap() {
                        for channel in &mut pixel.0[..3] {
                            *channel = channel.saturating_sub(30);
                        }
                    }
                }
                (duration, image)
            })
            .collect();
        Self {
            frames,
            duration,
            epoch: Instant::now(),
        }
    }
    // The source is a horizontal gradient at 30 Hz. Interpolate in time
    // and space, using one coordinate system for the entire shaped line.
    fn strips(&self, ms: f64, width: u32) -> Vec<(u32, u32, Hsla)> {
        let time = ms % self.duration as f64;
        let i = self.frames.partition_point(|(end, _)| *end as f64 <= time);
        let (end, current) = &self.frames[i];
        let next = &self.frames[(i + 1) % self.frames.len()].1;
        let start = if i == 0 { 0 } else { self.frames[i - 1].0 };
        let t = ((time - start as f64) / (end - start) as f64) as f32;
        let mut strips = Vec::new();
        let mut last = None;
        let mut start = 0;
        for x in 0..width {
            let u = ((x as f32 + 0.5) * current.width() as f32 / width as f32 - 0.5)
                .clamp(0., (current.width() - 1) as f32);
            let col = u as u32;
            let right = (col + 1).min(current.width() - 1);
            let sample = |image: &::image::RgbaImage, k: usize| {
                let a = image.get_pixel(col, image.height() / 2)[k] as f32;
                let b = image.get_pixel(right, image.height() / 2)[k] as f32;
                a + (b - a) * u.fract()
            };
            let color = u32::from_be_bytes(std::array::from_fn(|k| {
                let a = sample(current, k);
                (a + (sample(next, k) - a) * t).round() as u8
            }));
            if last == Some(color) {
                continue;
            }
            if let Some(previous) = last.replace(color) {
                strips.push((start, x, rgba(previous).into()));
            }
            start = x;
        }
        if let Some(c) = last {
            strips.push((start, width, rgba(c).into()));
        }
        strips
    }
}
fn sweep(thinking: bool, light: bool) -> &'static Sweep {
    macro_rules! asset {
        ($file:literal, $light:literal) => {{
            static DATA: LazyLock<Sweep> = LazyLock::new(|| {
                Sweep::decode(include_bytes!(concat!(
                    "../../../src/renderer/src/assets/",
                    $file,
                    ".webp"
                )), $light)
            });
            &*DATA
        }};
    }
    match (thinking, light) {
        (true, false) => asset!("thinking-shimmer-dark", false),
        (true, true) => asset!("thinking-shimmer-light", true),
        (false, false) => asset!("status-shimmer-dark", false),
        (false, true) => asset!("status-shimmer-light", true),
    }
}

// Use the original animation as a text mask. Keep the shaped glyph positions
// fixed across the sweep, including ligatures and fallback fonts.
pub fn swipe(label: String, thinking: bool) -> Div {
    let text = SharedString::from(label);
    let height = if thinking { 20. } else { 15. };
    div()
        .relative()
        .min_w_0()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_size(px(12.5))
        .font_weight(FontWeight(480.))
        .line_height(px(height))
        .child(div().opacity(0.).child(text.clone()))
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, _, w, _| {
                    let anim = sweep(thinking, theme::light());
                    let elapsed = anim.epoch.elapsed().as_secs_f64() * 1000.;

                    let font = w.text_style().font();
                    let run = TextRun {
                        font,
                        len: text.len(),
                        color: gpui::white(),
                        background_color: None,
                        underline: None,
                        strikethrough: None,
                    };
                    let width = f32::from(bounds.size.width);
                    if width <= 0. {
                        return;
                    }
                    let scale = w.scale_factor();
                    let left = (f32::from(bounds.origin.x) * scale).round();
                    let right = (f32::from(bounds.right()) * scale).round();
                    let strips = anim.strips(elapsed, (right - left) as u32);
                    let runs = [run];
                    let system = w.text_system();
                    let mut line = system.shape_line(text.clone(), px(12.5), &runs, None);
                    if line.width > bounds.size.width {
                        let mut wrapper = system.line_wrapper(runs[0].font.clone(), px(12.5));
                        let (short, spans) = wrapper.truncate_line(
                            text.clone(), bounds.size.width, "…", &runs, TruncateFrom::End,
                        );
                        line = system.shape_line(short, px(12.5), &spans, None);
                    }
                    let baseline = bounds.origin
                        + point(px(0.), (px(height) + line.ascent - line.descent) / 2.);
                    for run in &line.runs {
                        for (i, glyph) in run.glyphs.iter().enumerate() {
                            let origin = baseline + glyph.position;
                            let next = run.glyphs.get(i + 1).map_or(line.width, |g| g.position.x);
                            if glyph.is_emoji {
                                let _ =
                                    w.paint_emoji(origin, run.font_id, glyph.id, line.font_size);
                                continue;
                            }
                            // Keep overhanging strokes and ligatures. Only paint the
                            // strips intersecting this glyph, snapped to device pixels.
                            let padding = if text.is_ascii() {
                                3.
                            } else {
                                f32::from(line.font_size)
                            } * scale;
                            let min = (f32::from(glyph.position.x) * scale - padding).floor();
                            let max = (f32::from(next) * scale + padding).ceil();
                            let first = strips.partition_point(|&(_, end, _)| end as f32 <= min);
                            for &(start, end, color) in &strips[first..] {
                                if start as f32 >= max {
                                    break;
                                }
                                let clip = Bounds::new(
                                    point(px((left + start as f32) / scale), bounds.origin.y),
                                    size(px((end - start) as f32 / scale), bounds.size.height),
                                );
                                w.with_content_mask(Some(ContentMask { bounds: clip }), |w| {
                                    let _ = w.paint_glyph(
                                        origin,
                                        run.font_id,
                                        glyph.id,
                                        line.font_size,
                                        color,
                                    );
                                });
                            }
                        }
                    }
                    #[cfg(feature = "visual-check")]
                    if thinking {
                        super::visual::record_frame();
                    }
                    w.request_animation_frame();
                },
            )
            .absolute()
            .inset_0(),
        )
}

#[::core::prelude::v1::test]
fn status_frames_change_and_loop() {
    for thinking in [true, false] {
        for light in [true, false] {
            let anim = sweep(thinking, light);
            let frame = anim.strips(anim.duration as f64 / 2., 100);
            assert!(frame.len() > 16);
            if light {
                for (end, _) in &anim.frames {
                    let strips = anim.strips(*end as f64, 256);
                    assert!(strips.iter().all(|(_, _, c)| c.l <= 0.40 && c.a == 1.));
                }
                let darkest = frame.iter().map(|(_, _, c)| c.l).fold(1., f32::min);
                let palest = frame.iter().map(|(_, _, c)| c.l).fold(0., f32::max);
                assert!(palest - darkest > 0.30);
            }
            assert_eq!(frame.first().unwrap().0, 0);
            assert_eq!(frame.last().unwrap().1, 100);
            assert!(frame.windows(2).all(|w| w[0].1 == w[1].0));
            assert_ne!(frame, anim.strips(anim.duration as f64 / 2. + 16., 100));
            assert_eq!(anim.strips(anim.duration as f64, 100), anim.strips(0., 100));
        }
    }
}

// Store interpolation in the element tree so virtualized rows and separate
// windows never share hover state. The hitbox leaves scroll handling intact.
pub fn hover_fill(radius: f32, alpha: f32) -> impl IntoElement {
    canvas(
        |bounds, w, _| w.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |bounds, hit, w, _| {
            let target = if hit.is_hovered(w) { 1. } else { 0. };
            let now = Instant::now();
            w.with_global_id("hover-fill".into(), |id, w| {
                w.with_element_state(id, |state: Option<(Instant, f32, f32)>, w| {
                    let (mut start, mut from, old) = state.unwrap_or((now, 0., 0.));
                    let mut t = (now - start).as_secs_f32() / 0.14;
                    let value = from + (old - from) * ease(t);
                    if old != target {
                        from = value;
                        start = now;
                        t = 0.;
                    }
                    if t < 1. && from != target {
                        w.request_animation_frame();
                    }
                    if value > 0. {
                        let mut color = rgb(if theme::light() { 0 } else { 0xffffff });
                        color.a = alpha * value;
                        w.paint_quad(fill(bounds, color).corner_radii(px(radius)));
                    }
                    ((), (start, from, target))
                })
            });
        },
    )
    .absolute()
    .inset_0()
    .size_full()
}

pub const FEED_FADE: f32 = 30.;
pub fn dock_fade() -> Div {
    stage_fade(0., &[(0.25,0.1),(0.5,0.5),(0.8,0.92),(1.,1.)])
        .top(px(-FEED_FADE)).h(px(FEED_FADE))
}
pub fn header_fade() -> Div {
    stage_fade(1., &[(0.45, 0.96), (0.72, 0.65), (1., 0.)])
        .top_0()
        .h(px(92.))
}
fn stage_fade(start: f32, stops: &[(f32, f32)]) -> Div {
    let mut fade = div().absolute().left_0().right_0().flex().flex_col();
    let mut last = (0., start);
    for &(end, alpha) in stops {
        let stop = |a, p| {
            let mut color = theme::color(0x141414);
            color.a = a;
            linear_color_stop(color, p)
        };
        fade = fade.child(div().h(relative(end - last.0)).bg(linear_gradient(
            180.,
            stop(last.1, 0.),
            stop(alpha, 1.),
        )));
        last = (end, alpha);
    }
    fade
}

#[derive(Default)]
pub struct Hover {
    from: f32,
    target: f32,
    start: Option<Instant>,
}
impl Hover {
    pub fn sample(&mut self, active: bool, w: &mut Window) -> f32 {
        let target = if active { 1. } else { 0. };
        let t = self
            .start
            .map_or(1., |at| at.elapsed().as_secs_f32() / 0.12);
        let value = self.from + (self.target - self.from) * ease(t);
        if self.target != target {
            self.from = value;
            self.target = target;
            self.start = Some(Instant::now());
        }
        if (value - target).abs() > 0.001 {
            w.request_animation_frame();
            value
        } else {
            target
        }
    }
}

struct ResearchWidth {
    start: Instant,
    from: f32,
    target: f32,
}

impl ResearchWidth {
    fn sample(&mut self, now: Instant, target: f32) -> f32 {
        // CSS ease (.25,.1,.25,1), retargeted from the current painted width.
        let t = ((now - self.start).as_secs_f32() / 0.45).min(1.);
        let mut u = t;
        for _ in 0..5 {
            let x = u * (0.75 + u * (u - 0.75));
            u = (u - (x - t) / (0.75 - 1.5 * u + 3. * u * u)).clamp(0., 1.);
        }
        let value = if t >= 1. {
            self.target
        } else {
            self.from + (self.target - self.from) * u * (0.3 + u * (2.4 - 1.7 * u))
        };
        if target != self.target {
            *self = Self {
                start: now,
                from: value,
                target,
            };
        }
        value
    }
}

fn research_phase(now: Instant, period: f32) -> f32 {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    (now.duration_since(*START.get_or_init(|| now)).as_secs_f64() / period as f64).fract() as f32
}

pub fn research_bar(target: f32, live: bool) -> impl IntoElement {
    div()
        .relative()
        .ml(px(23.))
        .mt(px(2.))
        .mb(px(9.))
        .h(px(3.))
        .rounded(px(2.))
        .overflow_hidden()
        .bg(rgb(if theme::light() { 0xe3e3e3 } else { 0x2b2b2b }))
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, _, w, _| {
                    let now = Instant::now();
                    w.with_global_id("research-width".into(), |id, w| {
                        w.with_element_state(id, |state: Option<ResearchWidth>, w| {
                            let mut width = state.unwrap_or(ResearchWidth {
                                start: now,
                                from: target,
                                target,
                            });
                            let value = width.sample(now, target);
                            if live || value != target {
                                w.request_animation_frame();
                            }
                            let gradient = |a, b| {
                                linear_gradient(
                                    90.,
                                    linear_color_stop(a, 0.),
                                    linear_color_stop(b, 1.),
                                )
                            };
                            if value > 0. {
                                let mut bar = bounds;
                                bar.size.width *= value;
                                w.paint_quad(
                                    fill(bar, gradient(rgb(0x5d6ea8), rgb(0x8fa0d0)))
                                        .corner_radii(px(2.)),
                                );
                            }
                            if live {
                                let mut half = bounds;
                                half.origin.x +=
                                    bounds.size.width * (2. * research_phase(now, 1.6) - 1.);
                                half.size.width *= 0.5;
                                let clear = rgba(0x9aa4c400);
                                let peak = rgba(0x9aa4c433);
                                w.paint_quad(fill(half, gradient(clear, peak)));
                                half.origin.x += half.size.width;
                                w.paint_quad(fill(half, gradient(peak, clear)));
                            }
                            ((), width)
                        })
                    });
                },
            )
            .absolute()
            .inset_0()
            .size_full(),
        )
}

pub fn research_dot(color: u32, active: bool) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, w, _| {
            let mut ink = theme::color(color);
            let mut diameter = px(5.);
            if active {
                let pulse =
                    0.5 - 0.5 * (research_phase(Instant::now(), 1.2) * std::f32::consts::TAU).cos();
                diameter *= 0.8 + 0.35 * pulse;
                ink.a = 0.35 + 0.65 * pulse;
                w.paint_quad(fill(bounds, rgba(0x8297df22)).corner_radii(px(6.)));
                w.request_animation_frame();
            }
            let offset = (bounds.size.width - diameter) * 0.5;
            w.paint_quad(
                fill(
                    Bounds::new(
                        bounds.origin + point(offset, offset),
                        size(diameter, diameter),
                    ),
                    ink,
                )
                .corner_radii(px(3.)),
            );
        },
    )
    .size(px(11.))
    .flex_none()
}

#[::core::prelude::v1::test]
fn research_width_retargets_without_jumping() {
    let start = Instant::now();
    let mut width = ResearchWidth {
        start,
        from: 0.,
        target: 0.5,
    };
    let mid = start + std::time::Duration::from_millis(225);
    let value = width.sample(mid, 0.5);
    assert!((value - 0.4012).abs() < 0.001);
    assert_eq!(width.sample(mid, 1.), value);
    assert_eq!(width.sample(mid, 1.), value);
    assert_eq!(
        width.sample(mid + std::time::Duration::from_millis(450), 1.),
        1.
    );
}

pub fn typing() -> impl IntoElement {
    canvas(
        |_, _, _| (),
        |bounds, _, w, _| {
            let phase = research_phase(Instant::now(), 1.08);
            for n in 0..3 {
                let t = (phase - n as f32 * 0.125).rem_euclid(1.);
                let pulse = (t.min(0.5) * std::f32::consts::TAU).sin().powi(2);
                let mut ink = theme::color(0xababab);
                ink.a = 0.5 + 0.45 * pulse;
                let origin = bounds.origin + point(px(1. + n as f32 * 9.), px(9. - 4. * pulse));
                w.paint_quad(
                    fill(Bounds::new(origin, size(px(5.), px(5.))), ink).corner_radii(px(2.5)),
                );
            }
            w.request_animation_frame();
        },
    )
    .w(px(25.))
    .h(px(21.))
}
