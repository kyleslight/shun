use gpui::{HighlightStyle, StyledText, rgb};
use std::{ops::Range, path::Path, sync::LazyLock};
use syntect::{
    highlighting::{
        Color, HighlightState, Highlighter, RangedHighlightIterator, StyleModifier, Theme,
        ThemeItem,
    },
    parsing::{ParseState, ScopeStack, SyntaxSet},
};
use two_face::theme::EmbeddedThemeName;

static SYNTAXES: LazyLock<SyntaxSet> = LazyLock::new(two_face::syntax::extra_no_newlines);
static THEMES: LazyLock<[Theme; 2]> = LazyLock::new(|| {
    let themes = two_face::theme::extra();
    [
        (EmbeddedThemeName::CatppuccinMocha, (203, 166, 247)),
        (EmbeddedThemeName::CatppuccinLatte, (114, 51, 185)),
    ]
    .map(|(name, (r, g, b))| {
        let mut theme = themes.get(name).clone();
        theme.scopes.push(ThemeItem {
            scope: "source.json constant.language.json".parse().unwrap(),
            style: StyleModifier {
                foreground: Some(Color { r, g, b, a: 255 }),
                ..Default::default()
            },
        });
        theme
    })
});

pub(super) const LINE_LIMIT: usize = 3000;

struct Span {
    range: Range<usize>,
    colors: [u32; 2],
}

fn foreground(c: Color) -> u32 {
    u32::from_be_bytes([0, c.r, c.g, c.b])
}

#[derive(Default)]
pub(super) struct Highlights(Vec<Vec<Span>>);

impl Highlights {
    // A single parse feeds both palettes so a theme switch needs no new disk read.
    pub(super) fn parse(path: &str, text: &str) -> Self {
        let path = Path::new(path);
        let Some(syntax) = path
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| SYNTAXES.find_syntax_by_extension(n))
            .or_else(|| {
                let ext = path.extension()?.to_str()?.to_ascii_lowercase();
                SYNTAXES.find_syntax_by_extension(match ext.as_str() {
                    "jsx" => "tsx",
                    "mjs" | "cjs" => "js",
                    "mts" | "cts" => "ts",
                    "jsonl" | "ndjson" | "jsonc" => "json",
                    _ => &ext,
                })
            })
            .or_else(|| {
                text.lines()
                    .next()
                    .filter(|s| s.len() <= 512 && s.starts_with("#!"))
                    .and_then(|s| SYNTAXES.find_syntax_by_first_line(s))
            })
        else {
            return Self::default();
        };
        let mut parser = ParseState::new(syntax);
        let dark = Highlighter::new(&THEMES[0]);
        let light = Highlighter::new(&THEMES[1]);
        let mut dark_state = HighlightState::new(&dark, ScopeStack::new());
        let mut light_state = HighlightState::new(&light, ScopeStack::new());
        let mut lines = Vec::new();
        for line in text.lines().take(LINE_LIMIT) {
            // Bound work on minified bundles without cutting the displayed source.
            if line.len() > 16384 {
                lines.push(Vec::new());
                continue;
            }
            let Ok(ops) = parser.parse_line(line, &SYNTAXES) else {
                break;
            };
            let a = RangedHighlightIterator::new(&mut dark_state, &ops, line, &dark);
            let b = RangedHighlightIterator::new(&mut light_state, &ops, line, &light);
            let mut spans: Vec<Span> = Vec::new();
            for ((d, _, range), (l, _, _)) in a.zip(b) {
                let colors = [foreground(d.foreground), foreground(l.foreground)];
                if let Some(last) = spans.last_mut()
                    && last.colors == colors
                {
                    last.range.end = range.end;
                } else {
                    spans.push(Span { range, colors });
                }
            }
            lines.push(spans);
        }
        Self(lines)
    }

    pub(super) fn line(&self, index: usize, text: &str, light: bool) -> StyledText {
        let styles = self.0.get(index).into_iter().flatten().map(|span| {
            (
                span.range.clone(),
                HighlightStyle {
                    color: Some(rgb(span.colors[light as usize]).into()),
                    ..Default::default()
                },
            )
        });
        StyledText::new(text.to_owned()).with_highlights(styles)
    }
}

#[cfg(test)]
mod tests {
    use super::Highlights;
    #[test]
    fn json_colors_preserve_unicode_and_types_in_both_themes() {
        let line = r#"{"名称": "示例", "count": 42, "ok": true, "none": null}"#;
        let h = Highlights::parse("dir/eq_box.json", line);
        for theme in 0..2 {
            let at = |word: &str| {
                h.0[0]
                    .iter()
                    .find(|s| s.range.contains(&line.find(word).unwrap()))
                    .unwrap()
                    .colors[theme]
            };
            assert_ne!(at("42"), at("true"));
            assert_ne!(at("名称"), at("示例"));
            assert_ne!(at("count"), at("42"));
            assert_ne!(at("名称"), at("true"));
            assert!(h.0[0].iter().all(|s| line.get(s.range.clone()).is_some()));
        }
    }
    #[test]
    fn source_and_plain_text() {
        let mut missing = vec![];
        for (name, line) in [
            ("app.tsx", "const view = <Box x={2} />;"),
            ("app.jsx", "const view = <Box x={2} />;"),
            ("app.ts", "const id: number = 42;"),
            ("app.js", "const name = 'demo';"),
            ("app.mjs", "const name = 'demo';"),
            ("app.py", "def run(n=1): # note"),
            ("app.rs", "let count: usize = 123;"),
            ("app.go", "func main() { println(42) }"),
            ("App.java", "public class App { int x = 1; }"),
            ("app.c", "int main() { return 0; }"),
            ("app.cpp", "int main() { return 0; }"),
            ("app.cs", "public int n = 1;"),
            ("app.swift", "let count = 1 // note"),
            ("app.kt", "val count = 1 // note"),
            ("app.rb", "puts 'hello'"),
            ("app.php", "<?php echo 'hello';"),
            ("app.vue", "<template><span>Test</span></template>"),
            ("index.html", "<div class='hello'>Hi</div>"),
            ("styles.css", "body { color: #fff; }"),
            ("env.sh", "echo 'hello' # note"),
            ("data.yaml", "items: [1, 2]"),
            ("config.toml", "count = 5"),
            ("query.sql", "SELECT * FROM users WHERE id = 1;"),
            ("README.md", "# Header"),
            ("Dockerfile", "FROM alpine:3.20"),
        ] {
            let h = Highlights::parse(name, line);
            if !(0..2).all(|theme| {
                h.0.first().is_some_and(|row| {
                    row.iter()
                        .any(|span| span.colors[theme] != row[0].colors[theme])
                })
            }) {
                missing.push(name);
            }
        }
        assert!(missing.is_empty(), "{missing:?}");
        assert!(
            Highlights::parse("unknown.xyzabc", "ordinary text")
                .0
                .is_empty()
        );
        let h = Highlights::parse("example.ts", "/* hello\nworld */ const x = 1;");
        assert_eq!(h.0[0][0].colors, h.0[1][0].colors);
        assert!(h.0[1].len() > 2);
    }
}
