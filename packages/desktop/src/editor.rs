// Adapted from GPUI 0.3.0 examples/input.rs, Copyright 2022-2025 Zed Industries, Inc.
// Apache-2.0 (see LICENSE-GPUI). Modified for the Shun composer and search field.
use std::ops::Range;

use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, ElementId, ElementInputHandler, Entity,
    EntityInputHandler, FocusHandle, Focusable, GlobalElementId, KeyBinding, LayoutId, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, PaintQuad, Pixels, Point, SharedString, Style,
    TextRun, UTF16Selection, UnderlineStyle, Window, WrappedLine, actions, div, fill, point,
    prelude::*, px, relative, size,
};

use unicode_segmentation::*;

actions!(
    text_input,
    [
        Newline,
        Undo,
        Redo,
        Above,
        Below,
        Backspace,
        Delete,
        Left,
        Right,
        SelectLeft,
        SelectRight,
        SelectAll,
        LineStart,
        LineEnd,
        SelectStart,
        SelectEnd,
        SelectAbove,
        SelectBelow,
        SelectHome,
        SelectEndOfText,
        WordLeft,
        WordRight,
        SelectWordLeft,
        SelectWordRight,
        DeleteLineStart,
        DeleteWordLeft,
        DeleteWordRight,
        Home,
        End,
        ShowCharacterPalette,
        Paste,
        Cut,
        Copy,
    ]
);

struct Layout {
    text: SharedString,
    lines: Vec<WrappedLine>,
    height: Pixels,
    horizontal: Pixels,
    offset: Pixels,
    downstream: Option<usize>,
}
impl Layout {
    fn position(&self, mut ix: usize) -> Point<Pixels> {
        let downstream = self.downstream == Some(ix);
        let mut y = -self.offset;
        for line in &self.lines {
            if ix <= line.len() {
                let pos = line.position_for_index(ix, self.height).unwrap_or_default();
                if downstream
                    && pos.y + self.height < line.size(self.height).height
                    && line
                        .closest_index_for_position(
                            point(px(-1.), pos.y + self.height * 1.5),
                            self.height,
                        )
                        .unwrap_or_else(|i| i)
                        == ix
                {
                    return point(px(0.), y + pos.y + self.height);
                }
                return point(-self.horizontal, y) + pos;
            }
            ix -= line.len() + 1;
            y += line.size(self.height).height;
        }
        point(px(0.), y)
    }
    fn index(&self, mut pos: Point<Pixels>) -> usize {
        let mut start = 0;
        pos.x += self.horizontal;
        pos.y += self.offset;
        if pos.y < px(0.) {
            return 0;
        }
        for line in &self.lines {
            let height = line.size(self.height).height;
            if pos.y < height {
                return (start
                    + line
                        .closest_index_for_position(pos, self.height)
                        .unwrap_or_else(|ix| ix))
                .min(self.text.len());
            }
            start += line.len() + 1;
            pos.y -= height;
        }
        self.text.len()
    }
}
type Edit = (SharedString, Range<usize>);
pub struct TextInput {
    pub font_size: f32,
    rename: bool,
    multiline: bool,
    downstream: bool,
    undo: Vec<Edit>,
    redo: Vec<Edit>,
    blink: super::motion::Caret,
    focus_handle: FocusHandle,
    pub content: SharedString,
    placeholder: SharedString,
    selected_range: Range<usize>,
    selection_reversed: bool,
    pub marked_range: Option<Range<usize>>,
    last_layout: Option<Layout>,
    last_bounds: Option<Bounds<Pixels>>,
    is_selecting: bool,
}

impl TextInput {
    pub fn replying(&mut self, active: bool, cx: &mut Context<Self>) {
        self.placeholder = if active {
            "Reply…"
        } else {
            "Message Shun…"
        }
        .into();
        cx.notify();
    }

    pub fn rename_mode(&mut self, rename: bool) {
        self.rename = rename;
        self.multiline = !rename;
    }
    #[cfg(feature = "visual-check")]
    pub fn exercise(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        assert!(self.content.is_empty());
        self.replace_text_in_range(None, "中文😀", w, cx);
        self.replace_text_in_range(None, "\n第二行", w, cx);
        assert_eq!(self.content.as_ref(), "中文😀\n第二行");
        self.restore(false, w, cx);
        assert_eq!(self.content.as_ref(), "中文😀");
        self.restore(true, w, cx);
        assert_eq!(self.offset_to_utf16(self.content.len()), 8);
        self.reset(w, cx);
        println!("multiline-undo-redo ok");
    }
    fn checkpoint(&mut self) {
        if self.marked_range.is_some() {
            return;
        }
        self.redo.clear();
        self.undo
            .push((self.content.clone(), self.selected_range.clone()));
        if self.undo.len() > 100 {
            self.undo.remove(0);
        }
    }
    fn restore(&mut self, redo: bool, w: &Window, cx: &mut Context<Self>) {
        self.downstream = false;
        let (from, to) = if redo {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        if let Some((text, range)) = from.pop() {
            to.push((self.content.clone(), self.selected_range.clone()));
            self.content = text;
            self.selected_range = range;
            self.selection_reversed = false;
            self.marked_range = None;
            w.notify_text_input_changed(&self.focus_handle);
            cx.notify();
        }
    }
    fn edge(&mut self, end: bool, extend: bool, w: &Window, cx: &mut Context<Self>) {
        let ix = self.cursor_offset();
        let target = if let Some(layout) = self
            .last_layout
            .as_ref()
            .filter(|l| l.text == self.content && !l.text.is_empty())
        {
            let pos = layout.position(ix);
            layout.index(point(
                px(if end { 1e8 } else { -1. }),
                pos.y + layout.height * 0.5,
            ))
        } else if end {
            self.content[ix..]
                .find('\n')
                .map_or(self.content.len(), |i| i + ix)
        } else {
            self.content[..ix].rfind('\n').map_or(0, |i| i + 1)
        };
        self.jump(target, extend, w, cx);
        self.downstream = !end;
    }
    fn jump(&mut self, target: usize, extend: bool, w: &Window, cx: &mut Context<Self>) {
        if extend {
            self.select_to(target, w, cx)
        } else {
            self.move_to(target, w, cx)
        }
    }
    fn word(&self, ix: usize) -> Range<usize> {
        if self.content.is_empty() {
            return 0..0;
        }
        let at = if ix >= self.content.len() {
            self.previous_boundary(self.content.len())
        } else {
            ix
        };
        #[cfg(target_os = "macos")]
        {
            use objc2_app_kit::NSAttributedStringAppKitAdditions;
            use objc2_foundation::{NSAttributedString, NSString};
            let text = NSAttributedString::from_nsstring(&NSString::from_str(&self.content));
            let r = text.doubleClickAtIndex(self.offset_to_utf16(at));
            self.range_from_utf16(&(r.location..r.location + r.length))
        }
        #[cfg(not(target_os = "macos"))]
        self.content
            .split_word_bound_indices()
            .find(|(i, v)| i + v.len() > at)
            .map_or(at..at, |(i, v)| i..i + v.len())
    }
    fn word_jump(&mut self, right: bool, extend: bool, w: &Window, cx: &mut Context<Self>) {
        let mut ix = self.cursor_offset();
        while if right {
            ix < self.content.len()
        } else {
            ix > 0
        } {
            let range = self.word(if right {
                ix
            } else {
                self.previous_boundary(ix)
            });
            let target = if right { range.end } else { range.start };
            if target == ix {
                break;
            }
            ix = target;
            if self.content[range].chars().any(char::is_alphanumeric) {
                break;
            }
        }
        self.jump(ix, extend, w, cx)
    }
    fn vertical(&mut self, step: f32, extend: bool, w: &Window, cx: &mut Context<Self>) {
        if let Some(layout) = &self.last_layout {
            let pos = layout.position(self.cursor_offset());
            self.jump(
                layout.index(pos + point(px(0.), layout.height * (step + 0.5))),
                extend,
                w,
                cx,
            );
        }
    }

    fn left(&mut self, _: &Left, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.move_to(self.previous_boundary(self.cursor_offset()), window, cx);
        } else {
            self.move_to(self.selected_range.start, window, cx)
        }
    }

    fn right(&mut self, _: &Right, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.move_to(self.next_boundary(self.selected_range.end), window, cx);
        } else {
            self.move_to(self.selected_range.end, window, cx)
        }
    }

    fn select_left(&mut self, _: &SelectLeft, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.previous_boundary(self.cursor_offset()), window, cx);
    }

    fn select_right(&mut self, _: &SelectRight, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.next_boundary(self.cursor_offset()), window, cx);
    }

    fn select_all(&mut self, _: &SelectAll, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(0, window, cx);
        self.select_to(self.content.len(), window, cx)
    }

    fn home(&mut self, _: &Home, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(0, window, cx);
    }

    fn end(&mut self, _: &End, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.content.len(), window, cx);
    }

    fn erase_to(&mut self, word: bool, right: bool, w: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            if word {
                self.word_jump(right, true, w, cx)
            } else {
                self.edge(right, true, w, cx)
            }
        }
        if !self.selected_range.is_empty() {
            self.replace_text_in_range(None, "", w, cx)
        }
    }
    fn backspace(&mut self, _: &Backspace, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            let prev = self.previous_boundary(self.cursor_offset());
            if self.cursor_offset() == prev {
                window.play_system_bell();
                return;
            }
            self.select_to(prev, window, cx)
        }
        self.replace_text_in_range(None, "", window, cx)
    }

    fn delete(&mut self, _: &Delete, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            let next = self.next_boundary(self.cursor_offset());
            if self.cursor_offset() == next {
                window.play_system_bell();
                return;
            }
            self.select_to(next, window, cx)
        }
        self.replace_text_in_range(None, "", window, cx)
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.is_selecting = true;
        self.focus_handle.focus(window, cx);
        #[cfg(windows)]
        {
            crate::windows_input::show_keyboard(window);
            cx.stop_propagation();
        }
        #[cfg(not(windows))]
        window.request_virtual_keyboard();

        let ix = self.index_for_mouse_position(event.position);
        if event.click_count >= 2 && !self.content.is_empty() {
            self.is_selecting = false;
            self.selected_range = if event.click_count == 2 {
                let mut hit = ix;
                if let (Some(layout), Some(bounds)) = (&self.last_layout, self.last_bounds) {
                    let p = event.position - bounds.origin;
                    let pos = layout.position(ix);
                    if ix > 0 && (p.y < pos.y || (p.y < pos.y + layout.height && p.x < pos.x)) {
                        hit = self.previous_boundary(ix);
                    }
                }
                self.word(hit)
            } else {
                let start = self.content[..ix].rfind('\n').map_or(0, |i| i + 1);
                let end = self.content[ix..]
                    .find('\n')
                    .map_or(self.content.len(), |i| ix + i + 1);
                start..end
            };
            self.selection_reversed = false;
            self.downstream = false;
            self.blink.reset();
            window.notify_text_selection_changed(&self.focus_handle);
            cx.notify();
        } else {
            self.jump(ix, event.modifiers.shift, window, cx);
            self.downstream = self
                .last_layout
                .as_ref()
                .zip(self.last_bounds)
                .is_some_and(|(l, b)| event.position.y - b.origin.y >= l.position(ix).y + l.height);
        }
    }

    fn on_mouse_up(&mut self, _: &MouseUpEvent, _window: &mut Window, _: &mut Context<Self>) {
        self.is_selecting = false;
    }

    fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_selecting {
            self.select_to(self.index_for_mouse_position(event.position), window, cx);
        }
    }

    fn show_character_palette(
        &mut self,
        _: &ShowCharacterPalette,
        window: &mut Window,
        _: &mut Context<Self>,
    ) {
        window.show_character_palette();
    }

    fn paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            self.paste_text(text, window, cx)
        }
    }
    pub fn paste_text(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        let text = if self.multiline {
            text.replace("\r\n", "\n")
        } else {
            text.replace(['\r', '\n'], " ")
        };
        self.replace_text_in_range(None, &text, window, cx);
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        if !self.selected_range.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.content[self.selected_range.clone()].to_string(),
            ));
        }
    }
    fn cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        if !self.selected_range.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.content[self.selected_range.clone()].to_string(),
            ));
            self.replace_text_in_range(None, "", window, cx)
        }
    }

    fn move_to(&mut self, offset: usize, window: &Window, cx: &mut Context<Self>) {
        self.downstream = false;
        self.selected_range = offset..offset;
        self.selection_reversed = false;
        self.blink.reset();
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify()
    }

    fn cursor_offset(&self) -> usize {
        if self.selection_reversed {
            self.selected_range.start
        } else {
            self.selected_range.end
        }
    }

    fn index_for_mouse_position(&self, position: Point<Pixels>) -> usize {
        if self.content.is_empty() {
            return 0;
        }

        let (Some(bounds), Some(line)) = (self.last_bounds.as_ref(), self.last_layout.as_ref())
        else {
            return 0;
        };
        if position.y < bounds.top() {
            return 0;
        }
        if position.y > bounds.bottom() {
            return self.content.len();
        }
        line.index(position - bounds.origin)
    }

    fn select_to(&mut self, offset: usize, window: &Window, cx: &mut Context<Self>) {
        self.downstream = false;
        if self.selection_reversed {
            self.selected_range.start = offset
        } else {
            self.selected_range.end = offset
        };
        if self.selected_range.end < self.selected_range.start {
            self.selection_reversed = !self.selection_reversed;
            self.selected_range = self.selected_range.end..self.selected_range.start;
        }
        self.blink.reset();
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify()
    }

    fn offset_from_utf16(&self, offset: usize) -> usize {
        let mut utf8_offset = 0;
        let mut utf16_count = 0;

        for ch in self.content.chars() {
            if utf16_count >= offset {
                break;
            }
            utf16_count += ch.len_utf16();
            utf8_offset += ch.len_utf8();
        }

        utf8_offset
    }

    fn offset_to_utf16(&self, offset: usize) -> usize {
        let mut utf16_offset = 0;
        let mut utf8_count = 0;

        for ch in self.content.chars() {
            if utf8_count >= offset {
                break;
            }
            utf8_count += ch.len_utf8();
            utf16_offset += ch.len_utf16();
        }

        utf16_offset
    }

    fn range_to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.offset_to_utf16(range.start)..self.offset_to_utf16(range.end)
    }

    fn range_from_utf16(&self, range_utf16: &Range<usize>) -> Range<usize> {
        self.offset_from_utf16(range_utf16.start)..self.offset_from_utf16(range_utf16.end)
    }

    fn previous_boundary(&self, offset: usize) -> usize {
        self.content
            .grapheme_indices(true)
            .rev()
            .find_map(|(idx, _)| (idx < offset).then_some(idx))
            .unwrap_or(0)
    }

    fn next_boundary(&self, offset: usize) -> usize {
        self.content
            .grapheme_indices(true)
            .find_map(|(idx, _)| (idx > offset).then_some(idx))
            .unwrap_or(self.content.len())
    }

    pub fn set_content(&mut self, text: String, window: &Window, cx: &mut Context<Self>) {
        self.reset(window, cx);
        self.selected_range = if self.rename {
            text.len()..text.len()
        } else {
            0..text.len()
        };
        self.content = text.into();
        self.blink.reset();
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }
    pub fn reset(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.undo.clear();
        self.redo.clear();
        self.downstream = false;
        self.content = "".into();
        self.selected_range = 0..0;
        self.selection_reversed = false;
        self.marked_range = None;
        self.last_layout = None;
        self.last_bounds = None;
        self.is_selecting = false;
        self.blink.reset();
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }
}

impl EntityInputHandler for TextInput {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.range_from_utf16(&range_utf16);
        actual_range.replace(self.range_to_utf16(&range));
        Some(self.content[range].to_string())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.range_to_utf16(&self.selected_range),
            reversed: self.selection_reversed,
        })
    }

    fn set_selected_text_range(
        &mut self,
        range_utf16: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.selected_range = self.range_from_utf16(&range_utf16);
        self.selection_reversed = false;
        self.blink.reset();
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn text_length_utf16(
        &mut self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.content.encode_utf16().count())
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        self.marked_range
            .as_ref()
            .map(|range| self.range_to_utf16(range))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.marked_range = None;
        self.blink.reset();
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.downstream = false;
        self.checkpoint();
        let range = range_utf16
            .as_ref()
            .map(|range_utf16| self.range_from_utf16(range_utf16))
            .or(self.marked_range.clone())
            .unwrap_or(self.selected_range.clone());

        let filtered;
        let new_text = if self.rename {
            let kept = self.content[..range.start].encode_utf16().count()
                + self.content[range.end..].encode_utf16().count();
            let mut remaining = 120usize.saturating_sub(kept);
            filtered = new_text
                .chars()
                .filter(|c| !matches!(c, '\r' | '\n'))
                .take_while(|c| {
                    if c.len_utf16() > remaining {
                        return false;
                    }
                    remaining -= c.len_utf16();
                    true
                })
                .collect::<String>();
            filtered.as_str()
        } else {
            new_text
        };
        self.content =
            (self.content[0..range.start].to_owned() + new_text + &self.content[range.end..])
                .into();
        self.selected_range = range.start + new_text.len()..range.start + new_text.len();
        self.selection_reversed = false;
        self.marked_range.take();
        self.blink.reset();
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.downstream = false;
        self.checkpoint();
        let range = range_utf16
            .as_ref()
            .map(|range_utf16| self.range_from_utf16(range_utf16))
            .or(self.marked_range.clone())
            .unwrap_or(self.selected_range.clone());

        self.content =
            (self.content[0..range.start].to_owned() + new_text + &self.content[range.end..])
                .into();
        if !new_text.is_empty() {
            self.marked_range = Some(range.start..range.start + new_text.len());
        } else {
            self.marked_range = None;
        }
        let insertion_start_utf16 = self.offset_to_utf16(range.start);
        let inserted_length_utf16 = new_text.encode_utf16().count();
        self.selected_range = new_selected_range_utf16
            .map(|selected| {
                self.range_from_utf16(
                    &(insertion_start_utf16 + selected.start.min(inserted_length_utf16)
                        ..insertion_start_utf16 + selected.end.min(inserted_length_utf16)),
                )
            })
            .unwrap_or_else(|| range.start + new_text.len()..range.start + new_text.len());
        self.selection_reversed = false;

        self.blink.reset();
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let last_layout = self.last_layout.as_ref()?;
        if last_layout.text != self.content {
            return None;
        }
        let range = self.range_from_utf16(&range_utf16);
        let start = last_layout.position(range.start);
        let end = last_layout.position(range.end);
        Some(Bounds::new(
            bounds.origin + start,
            size((end.x - start.x).max(px(1.)), last_layout.height),
        ))
    }

    fn selection_bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Bounds<Pixels>> {
        self.bounds_for_range(range_utf16, bounds, window, cx)
            .into_iter()
            .collect()
    }

    fn character_index_for_point(
        &mut self,
        point: gpui::Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        let line_point = self.last_bounds?.localize(&point)?;
        let last_layout = self.last_layout.as_ref()?;

        if last_layout.text != self.content {
            return None;
        }
        let utf8_index = last_layout.index(line_point);
        Some(self.offset_to_utf16(utf8_index))
    }
}

struct TextElement {
    input: Entity<TextInput>,
}

struct PrepaintState {
    line: Option<Layout>,
    cursor: Option<PaintQuad>,
    selection: Vec<PaintQuad>,
}

impl Element for TextElement {
    type RequestLayoutState = ();
    type PrepaintState = PrepaintState;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        let input = self.input.read(cx);
        let text = input.content.clone();
        let multiline = input.multiline;
        let font = window.text_style().font();
        let font_size = window.text_style().font_size.to_pixels(window.rem_size());
        let h = window.line_height();
        let measure = window.request_measured_layout(style, move |known, available, w, _| {
            let width = known.width.or_else(|| match available.width {
                gpui::AvailableSpace::Definite(width) => Some(width),
                _ => None,
            });
            let height = if multiline && !text.is_empty() {
                let run = TextRun {
                    len: text.len(),
                    font: font.clone(),
                    color: Default::default(),
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                w.text_system()
                    .shape_text(
                        text.clone(),
                        font_size,
                        &[run],
                        width.map(|x| x.max(px(1.))),
                        None,
                    )
                    .map(|lines| {
                        lines
                            .iter()
                            .fold(px(0.), |y, l| y + l.size(h).height)
                            .clamp(h, px(168.))
                    })
                    .unwrap_or(h)
            } else {
                h
            };
            size(width.unwrap_or(px(0.)), height)
        });
        (measure, ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let input = self.input.read(cx);
        let content = input.content.clone();
        let selected_range = input.selected_range.clone();
        let cursor = input.cursor_offset();
        let style = window.text_style();

        let (display_text, text_color) = if content.is_empty() {
            (
                SharedString::from(super::theme::label(&input.placeholder).to_owned()),
                crate::theme::color(0x838383).into(),
            )
        } else {
            (content.clone(), style.color)
        };

        let run = TextRun {
            len: display_text.len(),
            font: style.font(),
            color: text_color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let runs = if let Some(marked_range) = input.marked_range.as_ref() {
            vec![
                TextRun {
                    len: marked_range.start,
                    ..run.clone()
                },
                TextRun {
                    len: marked_range.end - marked_range.start,
                    underline: Some(UnderlineStyle {
                        color: Some(run.color),
                        thickness: px(1.0),
                        wavy: false,
                    }),
                    ..run.clone()
                },
                TextRun {
                    len: display_text.len() - marked_range.end,
                    ..run
                },
            ]
            .into_iter()
            .filter(|run| run.len > 0)
            .collect()
        } else {
            vec![run]
        };

        let font_size = style.font_size.to_pixels(window.rem_size());
        let h = window.line_height();
        let lines = window
            .text_system()
            .shape_text(
                display_text,
                font_size,
                &runs,
                (!input.rename).then_some(bounds.size.width.max(px(1.))),
                None,
            )
            .unwrap()
            .into_vec();
        let full = lines.iter().fold(px(0.), |y, l| y + l.size(h).height);
        let height = full.clamp(h, if input.multiline { px(168.) } else { h });
        let mut layout = Layout {
            text: content,
            lines,
            height: h,
            horizontal: px(0.),
            offset: px(0.),
            downstream: input.downstream.then_some(cursor),
        };
        let pos = layout.position(cursor);
        if input.rename {
            let previous = input.last_layout.as_ref().map_or(px(0.), |l| l.horizontal);
            let visible = (bounds.size.width - px(2.)).max(px(0.));
            let end = layout.position(layout.text.len()).x;
            layout.horizontal = previous
                .min(pos.x)
                .min((end - visible).max(px(0.)))
                .max(pos.x - visible);
        }
        let old = input.last_layout.as_ref().map_or(px(0.), |l| l.offset);
        layout.offset = old
            .min((full - height).max(px(0.)))
            .min(pos.y)
            .max(pos.y + h - height);
        let mut selection = vec![];
        let caret = if selected_range.is_empty() {
            Some(fill(
                Bounds::new(bounds.origin + layout.position(cursor), size(px(1.), h)),
                crate::theme::color(0xeeeeee),
            ))
        } else {
            let a = layout.position(selected_range.start);
            let b = layout.position(selected_range.end);
            let mut y = a.y.max(px(0.));
            while y <= b.y && y < height {
                let x = if y == a.y { a.x } else { px(0.) };
                let right = if y == b.y { b.x } else { bounds.size.width };
                selection.push(fill(
                    Bounds::new(
                        bounds.origin + point(x, y),
                        size((right - x).max(px(0.)), h),
                    ),
                    super::theme::selection(),
                ));
                y += h;
            }
            None
        };
        PrepaintState {
            line: Some(layout),
            cursor: caret,
            selection,
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus_handle = self.input.read(cx).focus_handle.clone();
        window.handle_input(
            &focus_handle,
            ElementInputHandler::new(bounds, self.input.clone()),
            cx,
        );
        if focus_handle.is_focused(window) {
            for selection in prepaint.selection.drain(..) {
                window.paint_quad(selection)
            }
        }
        let line = prepaint.line.take().unwrap();
        let mut origin = bounds.origin - point(line.horizontal, line.offset);
        for row in &line.lines {
            let h = row.size(line.height).height;
            if origin.y + h >= bounds.top() && origin.y < bounds.bottom() {
                row.paint(origin, line.height, gpui::TextAlign::Left, None, window, cx)
                    .unwrap();
            }
            origin.y += h;
        }

        let active = focus_handle.is_focused(window)
            && window.is_window_active()
            && prepaint.cursor.is_some();
        let visible = self.input.update(cx, |input, cx| {
            if input.marked_range.is_some() {
                input.blink.reset();
                active
            } else {
                input.blink.visible(active, 500, window, cx)
            }
        });
        if visible && let Some(cursor) = prepaint.cursor.take() {
            window.paint_quad(cursor);
        }

        self.input.update(cx, |input, _cx| {
            input.last_layout = Some(line);
            input.last_bounds = Some(bounds);
        });
    }
}

impl Render for TextInput {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .key_context(if self.multiline {
                "ComposerInput"
            } else {
                "TextInput"
            })
            .on_action(
                cx.listener(|s, _: &Newline, w, cx| s.replace_text_in_range(None, "\n", w, cx)),
            )
            .on_action(cx.listener(|s, _: &Undo, w, cx| s.restore(false, w, cx)))
            .on_action(cx.listener(|s, _: &Redo, w, cx| s.restore(true, w, cx)))
            .on_action(cx.listener(|s, _: &Above, w, cx| s.vertical(-1., false, w, cx)))
            .on_action(cx.listener(|s, _: &Below, w, cx| s.vertical(1., false, w, cx)))
            .track_focus(&self.focus_handle(cx))
            .cursor(CursorStyle::IBeam)
            .on_action(cx.listener(|s, _: &DeleteLineStart, w, cx| s.erase_to(false, false, w, cx)))
            .on_action(cx.listener(|s, _: &DeleteWordLeft, w, cx| s.erase_to(true, false, w, cx)))
            .on_action(cx.listener(|s, _: &DeleteWordRight, w, cx| s.erase_to(true, true, w, cx)))
            .on_action(cx.listener(Self::backspace))
            .on_action(cx.listener(Self::delete))
            .on_action(cx.listener(Self::left))
            .on_action(cx.listener(Self::right))
            .on_action(cx.listener(Self::select_left))
            .on_action(cx.listener(Self::select_right))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(|s, _: &LineStart, w, cx| s.edge(false, false, w, cx)))
            .on_action(cx.listener(|s, _: &LineEnd, w, cx| s.edge(true, false, w, cx)))
            .on_action(cx.listener(|s, _: &SelectStart, w, cx| s.edge(false, true, w, cx)))
            .on_action(cx.listener(|s, _: &SelectEnd, w, cx| s.edge(true, true, w, cx)))
            .on_action(cx.listener(|s, _: &SelectAbove, w, cx| s.vertical(-1., true, w, cx)))
            .on_action(cx.listener(|s, _: &SelectBelow, w, cx| s.vertical(1., true, w, cx)))
            .on_action(cx.listener(|s, _: &SelectHome, w, cx| s.select_to(0, w, cx)))
            .on_action(
                cx.listener(|s, _: &SelectEndOfText, w, cx| s.select_to(s.content.len(), w, cx)),
            )
            .on_action(cx.listener(|s, _: &WordLeft, w, cx| s.word_jump(false, false, w, cx)))
            .on_action(cx.listener(|s, _: &WordRight, w, cx| s.word_jump(true, false, w, cx)))
            .on_action(cx.listener(|s, _: &SelectWordLeft, w, cx| s.word_jump(false, true, w, cx)))
            .on_action(cx.listener(|s, _: &SelectWordRight, w, cx| s.word_jump(true, true, w, cx)))
            .on_action(cx.listener(Self::home))
            .on_action(cx.listener(Self::end))
            .on_action(cx.listener(Self::show_character_palette))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::copy))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .overflow_hidden()
            .w_full()
            .line_height(px(21.))
            .text_size(px(self.font_size))
            .child(div().w_full().child(TextElement { input: cx.entity() }))
    }
}

impl Focusable for TextInput {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

pub fn bind(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("shift-enter", Newline, Some("ComposerInput")),
        KeyBinding::new("up", Above, Some("ComposerInput")),
        KeyBinding::new("down", Below, Some("ComposerInput")),
        KeyBinding::new("cmd-z", Undo, None),
        KeyBinding::new("cmd-shift-z", Redo, None),
        KeyBinding::new("backspace", Backspace, None),
        KeyBinding::new("delete", Delete, None),
        KeyBinding::new("left", Left, None),
        KeyBinding::new("right", Right, None),
        KeyBinding::new("shift-left", SelectLeft, None),
        KeyBinding::new("shift-right", SelectRight, None),
        KeyBinding::load("secondary-a", Box::new(SelectAll), None, false, None, cx).unwrap(),
        KeyBinding::load("secondary-v", Box::new(Paste), None, false, None, cx).unwrap(),
        KeyBinding::load("secondary-c", Box::new(Copy), None, false, None, cx).unwrap(),
        KeyBinding::load("secondary-x", Box::new(Cut), None, false, None, cx).unwrap(),
        KeyBinding::new("cmd-left", LineStart, Some("ComposerInput")),
        KeyBinding::new("cmd-right", LineEnd, Some("ComposerInput")),
        KeyBinding::new("cmd-shift-left", SelectStart, Some("ComposerInput")),
        KeyBinding::new("cmd-shift-right", SelectEnd, Some("ComposerInput")),
        KeyBinding::new("shift-up", SelectAbove, Some("ComposerInput")),
        KeyBinding::new("shift-down", SelectBelow, Some("ComposerInput")),
        KeyBinding::new("cmd-shift-up", SelectHome, Some("ComposerInput")),
        KeyBinding::new("cmd-shift-down", SelectEndOfText, Some("ComposerInput")),
        KeyBinding::new("alt-left", WordLeft, Some("ComposerInput")),
        KeyBinding::new("alt-right", WordRight, Some("ComposerInput")),
        KeyBinding::new("alt-shift-left", SelectWordLeft, Some("ComposerInput")),
        KeyBinding::new("alt-shift-right", SelectWordRight, Some("ComposerInput")),
        KeyBinding::new("cmd-up", Home, Some("ComposerInput")),
        KeyBinding::new("cmd-down", End, Some("ComposerInput")),
        KeyBinding::new("cmd-backspace", DeleteLineStart, Some("ComposerInput")),
        KeyBinding::new("alt-backspace", DeleteWordLeft, Some("ComposerInput")),
        KeyBinding::new("alt-delete", DeleteWordRight, Some("ComposerInput")),
        KeyBinding::new("home", Home, Some("TextInput")),
        KeyBinding::new("home", LineStart, Some("ComposerInput")),
        KeyBinding::new("end", LineEnd, Some("ComposerInput")),
        KeyBinding::new("shift-home", SelectStart, Some("ComposerInput")),
        KeyBinding::new("shift-end", SelectEnd, Some("ComposerInput")),
        KeyBinding::new("end", End, Some("TextInput")),
        KeyBinding::new("ctrl-cmd-space", ShowCharacterPalette, None),
    ]);
}
pub fn editor(cx: &mut App, placeholder: &str, multiline: bool) -> Entity<TextInput> {
    cx.new(|cx| TextInput {
        font_size: 14.,
        rename: false,
        multiline,
        downstream: false,
        undo: vec![],
        redo: vec![],
        blink: Default::default(),
        focus_handle: cx.focus_handle(),
        content: "".into(),
        placeholder: placeholder.to_owned().into(),
        selected_range: 0..0,
        selection_reversed: false,
        marked_range: None,
        last_layout: None,
        last_bounds: None,
        is_selecting: false,
    })
}

#[cfg(feature = "visual-check")]
pub fn verify(input: Entity<TextInput>, w: &mut Window, cx: &mut App) {
    w.activate_window();
    input.focus_handle(cx).focus(w, cx);
    let set = |text: &str, w: &mut Window, cx: &mut App| {
        input.update(cx, |s, cx| {
            s.reset(w, cx);
            s.replace_text_in_range(None, text, w, cx)
        });
        w.draw(cx).clear(cx);
        f32::from(input.read(cx).last_bounds.unwrap().size.height)
    };
    let key = |key: &'static str, w: &mut Window, cx: &mut App| {
        w.dispatch_keystroke(gpui::Keystroke::parse(key).unwrap(), cx);
        w.draw(cx).clear(cx);
        input.read(cx).selected_range.clone()
    };
    assert_eq!(set("one\nhello world\nthree", w, cx), 63.);
    assert_eq!(key("cmd-left", w, cx), 16..16);
    assert_eq!(key("cmd-shift-right", w, cx), 16..21);
    assert_eq!(key("cmd-right", w, cx), 21..21);
    assert_eq!(key("cmd-shift-left", w, cx), 16..21);
    for (click_count, expected) in [(2, 4..9), (3, 4..16)] {
        let position = input.read(cx).last_bounds.unwrap().origin + point(px(14.), px(31.));
        w.dispatch_event(
            gpui::PlatformInput::MouseDown(MouseDownEvent {
                position,
                modifiers: Default::default(),
                button: MouseButton::Left,
                click_count,
                first_mouse: false,
            }),
            cx,
        );
        w.dispatch_event(
            gpui::PlatformInput::MouseUp(MouseUpEvent {
                position,
                modifiers: Default::default(),
                button: MouseButton::Left,
                click_count,
            }),
            cx,
        );
        assert_eq!(input.read(cx).selected_range, expected);
    }
    assert_eq!(set("输入框中文选词", w, cx), 21.);
    let range = input.read(cx).word(9);
    println!("Chinese word {:?}", &input.read(cx).content[range]);
    let long = "测试文字".repeat(120);
    assert_eq!(set(&long, w, cx), 168.);
    let ix = key("cmd-left", w, cx).start;
    assert!(ix > 0 && ix < long.len());
    assert_eq!(key("cmd-shift-right", w, cx), ix..long.len());
    assert_eq!(set("a\n\n\n", w, cx), 84.);
    assert_eq!(set("a", w, cx), 21.);
    set("one\nhello world", w, cx);
    assert_eq!(key("alt-shift-left", w, cx), 10..15);
    assert_eq!(key("cmd-up", w, cx), 0..0);
    assert_eq!(key("cmd-down", w, cx), 15..15);
    key("cmd-backspace", w, cx);
    assert_eq!(input.read(cx).content.as_ref(), "one\n");
    println!("composer check passed");
    cx.quit();
}
