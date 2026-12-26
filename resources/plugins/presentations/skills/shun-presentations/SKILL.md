---
name: shun-presentations
description: Default for creating editable PowerPoint presentations, slides, PPTX, PPT, 演示文稿, 幻灯片 and company templates with masters, brand assets, headers and footers. Batch export and review. Use a specialized editor for its own existing source format.
---

# Presentations

Use the included runner two directories above this file. On macOS/Linux call `sh /absolute/path/to/run.sh` with the arguments below. The runner selects an installed library or uses uv. Keep input, output and review files in the task workspace. On Windows invoke deck.py with Python 3.10+ and python-pptx 1.0.2. If absent, use `uv run --script /absolute/path/to/deck.py` with the same arguments for an isolated environment.

1. Reuse the supplied facts, files and verified sources in the assignment. Resolve only material evidence gaps. For routine slides, infer the audience and length from context. For a brief without a template, go directly to writing one compact JSON file. No need to probe unrelated plugins, author a generator, start a server or navigate a browser.
2. Use one takeaway per page. Lead with the answer. Vary composition to suit the evidence. Prefer native charts for comparisons, a single strong figure with context for a key result, and genuine images for visual subjects. Keep units, period and short attribution visible. Put full sources in notes. Respect the requested language and typography.
3. Run `sh /absolute/path/to/run.sh build brief.json result.pptx --preview review-1` once for the whole deck. Use a new review directory per revision. Read the overview PNGs and zoom in on suspect pages. Check text, glyphs, line breaks, contrast, data, spacing, and company marks. Repair the affected content and regenerate. Do not treat a successful file write or text extraction as visual approval.
4. Deliver the editable PPTX, plus PDF if requested. Retain JSON for revisions. Preview uses LibreOffice or Keynote on macOS and Poppler (pdftoppm and pdftotext). A rendering failure leaves the editable file intact. Use `preview result.pptx review-2` to repeat just that step. Report any missing validation precisely. Never claim testing in PowerPoint based on a different renderer.

## Company templates

Use only the template selected for this task. Never carry branding between clients. Run `inspect company.pptx` or `inspect company.potx` first. Assets resolve relative to the JSON. Preserve original dimensions, masters, fixed artwork, confidentiality wording and numbering conventions. No generic decorations are added in template mode.

- Fixed sample pages: `{"template":"company.pptx","slides":[{"replace":{"Headline":"Results","Summary":"Demand grew"}}]}`. One entry per original slide in order. Map unique text shape names to plain text. The first run supplies styling. Everything else, including sample text, charts, hyperlinks elsewhere and notes, is retained. Audit for old customer material. Set notes explicitly to replace old notes.
- For new pages using the real layouts: `{"template":"company.potx","slides":[{"master":0,"layout":0,"slots":{"0":"Review","1":"Operations"}},{"layout":1,"slots":{"0":"Findings","1":"Key findings"},"footer":"Internal","number":"2"}]}`. Zero-based master and layout indices, slots by inspected placeholder ID. New pages replace sample slides. Use a picture placeholder with `{"image":"photo.png"}`. Supply footer, number and date on pages where the layout provides those slots. For branding drawn on sample slides rather than a master, use fixed pages. Never silently substitute a generic deck.
- Use the template's fonts unless an approved substitute is necessary. Set theme.eastAsian explicitly for a different installed CJK face. Check the actual rendering.

## No template

```json
{"header":"Design review","footer":"Internal","theme":{"accent":"00786D"},"slides":[
  {"kind":"cover","title":"Design review","body":"Spring","showFooter":false},
  {"kind":"chart","title":"Completion increased","body":"Share of sessions, %","categories":["April","May"],"series":{"Completion":[43,58]},"notes":"Illustrative data"}
]}
```

Each page needs kind and title. Other kinds are section or statement (body), metric (value and body), columns (items of two or three heading/body objects), image (image path and body), table (rows including header, up to eight rows and six columns). Chart styles are column, bar and line. Optional theme keys are ink, paper, accent, muted, light (six-digit hex), font and eastAsian. Header, footer and logo (local image path) can be overridden per page. Set numbers to false at root to omit page numbers. For a requested layout outside this schema use the underlying editing library directly and reuse the preview step.
