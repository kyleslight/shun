use super::*;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;
#[derive(Default, Clone)]
pub(super) struct Editor {
    pub value: String,
    pub cursor: usize,
    history: Vec<String>,
    at: Option<usize>,
    saved: String,
    undo: Vec<(String, usize)>,
    killed: String,
    pub selection: usize,
    pub dismissed: bool,
}
impl Editor {
    pub fn set(&mut self, s: String) {
        self.cursor = s.len();
        self.value = s;
        self.selection = 0;
        self.dismissed = false;
    }
    pub fn reset(&mut self) {
        self.set(String::new());
        self.at = None;
        self.undo.clear();
        self.saved.clear()
    }
    pub fn submitted(&mut self) {
        if !self.value.is_empty()
            && !self.value.starts_with('/')
            && self.history.last() != Some(&self.value)
        {
            self.history.push(self.value.clone())
        }
        self.reset()
    }
    pub fn insert(&mut self, s: &str) {
        let s = clean(s);
        self.value.insert_str(self.cursor, &s);
        self.cursor += s.len();
        self.selection = 0;
        self.dismissed = false;
    }
    fn previous(&self) -> usize {
        self.value[..self.cursor]
            .grapheme_indices(true)
            .next_back()
            .map_or(0, |x| x.0)
    }
    fn next(&self) -> usize {
        self.cursor
            + self.value[self.cursor..]
                .graphemes(true)
                .next()
                .map_or(0, str::len)
    }
    fn home(&self) -> usize {
        self.value[..self.cursor].rfind('\n').map_or(0, |i| i + 1)
    }
    fn end(&self) -> usize {
        self.value[self.cursor..]
            .find('\n')
            .map_or(self.value.len(), |i| i + self.cursor)
    }
    fn left_word(&self) -> usize {
        let s = self.value[..self.cursor].trim_end();
        s.rfind(char::is_whitespace)
            .map_or(0, |i| i + s[i..].chars().next().unwrap().len_utf8())
    }
    fn right_word(&self) -> usize {
        let s = self.value[self.cursor..].trim_start();
        self.value.len() - s.len() + s.find(char::is_whitespace).unwrap_or(s.len())
    }
    fn vertical(&mut self, up: bool) {
        let start = self.home();
        let end = self.end();
        if (up && start > 0) || (!up && end < self.value.len()) {
            let col = self.value[start..self.cursor].width();
            let line = if up {
                self.value[..start - 1].rfind('\n').map_or(0, |i| i + 1)
            } else {
                end + 1
            };
            self.cursor = line;
            for g in self.value[line..].graphemes(true) {
                if g == "\n" || self.value[line..self.cursor].width() + g.width() > col {
                    break;
                }
                self.cursor += g.len()
            }
        } else if self.at.is_some() || self.value.is_empty() {
            if self.at.is_none() {
                self.saved = self.value.clone()
            }
            let len = self.history.len();
            let i = self.at.unwrap_or(len);
            let n = if up {
                i.saturating_sub(1)
            } else {
                (i + 1).min(len)
            };
            self.at = (n < len).then_some(n);
            self.set(self.history.get(n).unwrap_or(&self.saved).clone())
        }
    }
    pub fn checkpoint(&mut self) {
        if self.undo.len() >= 64 {
            self.undo.remove(0);
        }
        self.undo.push((self.value.clone(), self.cursor))
    }
    pub fn key(&mut self, k: event::KeyEvent) {
        let ctrl = k.modifiers.contains(M::CONTROL);
        let alt = k.modifiers.contains(M::ALT);
        if matches!(k.code, K::Char('z' | '_')) && ctrl {
            if let Some((s, i)) = self.undo.pop() {
                self.set(s);
                self.cursor = i
            }
            return;
        }
        if matches!(k.code, K::Backspace | K::Delete | K::Enter | K::Char(_)) {
            self.checkpoint();
        }
        self.selection = 0;
        self.dismissed = false;
        match k.code {
            K::Left if ctrl || alt => self.cursor = self.left_word(),
            K::Right if ctrl || alt => self.cursor = self.right_word(),
            K::Char('b') if alt => self.cursor = self.left_word(),
            K::Char('f') if alt => self.cursor = self.right_word(),
            K::Left => self.cursor = self.previous(),
            K::Right => self.cursor = self.next(),
            K::Char('b') if ctrl => self.cursor = self.previous(),
            K::Char('f') if ctrl => self.cursor = self.next(),
            K::Home => self.cursor = self.home(),
            K::End => self.cursor = self.end(),
            K::Char('a') if ctrl => self.cursor = self.home(),
            K::Char('e') if ctrl => self.cursor = self.end(),
            K::Char('u' | 'w' | 'k') if ctrl => {
                let (a, b) = match k.code {
                    K::Char('u') => (self.home(), self.cursor),
                    K::Char('w') => (self.left_word(), self.cursor),
                    _ => (self.cursor, self.end()),
                };
                self.killed = self.value.drain(a..b).collect();
                self.cursor = a;
            }
            K::Char('y') if ctrl => self.insert(&self.killed.clone()),
            K::Up => self.vertical(true),
            K::Down => self.vertical(false),
            K::Backspace => {
                let i = if ctrl || alt {
                    self.left_word()
                } else {
                    self.previous()
                };
                self.value.replace_range(i..self.cursor, "");
                self.cursor = i;
            }
            K::Delete => {
                let i = self.next();
                self.value.replace_range(self.cursor..i, "")
            }
            K::Enter => self.insert("\n"),
            K::Char(c) if !ctrl && !alt && !c.is_control() => self.insert(&c.to_string()),
            _ => {}
        }
    }
    pub fn layout(&self, width: usize, limit: usize, secret: bool) -> (Vec<String>, usize, usize) {
        let mut lines = vec![String::new()];
        let mut x = 0;
        let mut caret = (0, 0);
        for (i, g) in self.value.grapheme_indices(true) {
            let s = if secret { "•" } else { g };
            if x + s.width() > width {
                lines.push(String::new());
                x = 0
            }
            if i == self.cursor {
                caret = (lines.len() - 1, x)
            }
            if s == "\n" {
                lines.push(String::new());
                x = 0
            } else {
                lines.last_mut().unwrap().push_str(s);
                x += s.width()
            }
        }
        if self.cursor == self.value.len() {
            caret = (lines.len() - 1, x)
        }
        let start = (caret.0 + 1).saturating_sub(limit);
        (
            lines.into_iter().skip(start).take(limit).collect(),
            caret.0 - start,
            caret.1,
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unicode_edit() {
        let mut e = Editor::default();
        e.insert("你👩‍💻");
        assert_eq!(e.layout(3, 2, false).1, 1);
        e.key(K::Backspace.into());
        assert_eq!(e.value, "你");
        e.insert("\nabc");
        assert_eq!(e.layout(4, 1, false), (vec!["abc".into()], 0, 3));
        assert!(!e.layout(9, 2, true).0.join("").contains("abc"));
    }
}
