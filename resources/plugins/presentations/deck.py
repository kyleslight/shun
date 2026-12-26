# /// script
# requires-python = ">=3.10"
# dependencies = ["python-pptx==1.0.2"]
# ///
"""Build editable decks from compact briefs. Input paths are relative to the brief."""
import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import zipfile
from collections import Counter
from io import BytesIO
from pathlib import Path

from pptx import Presentation
from pptx.chart.data import CategoryChartData
from pptx.dml.color import RGBColor
from pptx.enum.chart import XL_CHART_TYPE
from pptx.enum.shapes import PP_PLACEHOLDER
from pptx.enum.text import MSO_AUTO_SIZE, MSO_ANCHOR, PP_ALIGN
from pptx.oxml.ns import qn
from pptx.opc.constants import RELATIONSHIP_TYPE as RT
from pptx.oxml.xmlchemy import OxmlElement
from pptx.util import Inches, Pt

CJK = re.compile(r'[\u3400-\u9fff\u3040-\u30ff\uac00-\ud7af]')
DEFAULT_FACE = {'darwin': 'Heiti SC', 'win32': 'Microsoft YaHei'}.get(sys.platform, 'Noto Sans CJK SC')


def require(condition, message):
    if not condition:
        raise ValueError(message)


def open_template(path):
    if path.suffix.lower() != '.potx':
        return Presentation(str(path))
    buf = BytesIO()
    with zipfile.ZipFile(path) as src, zipfile.ZipFile(buf, 'w') as out:
        for entry in src.infolist():
            data = src.read(entry)
            if entry.filename == '[Content_Types].xml':
                data = data.replace(b'presentationml.template.main+xml', b'presentationml.presentation.main+xml')
            out.writestr(entry, data)
    return Presentation(buf)


def describe(deck):
    def info(shape):
        return {'name': shape.name, 'text': shape.text[:90] if shape.has_text_frame else '',
                **({'slot': shape.placeholder_format.idx} if shape.is_placeholder else {})}
    return {'inches': [deck.slide_width.inches, deck.slide_height.inches],
            'masters': [{'fixed': [s.name for s in master.shapes if not s.is_placeholder],
                         'layouts': [{'name': layout.name, 'slots': [info(s) for s in layout.placeholders]}
                                     for layout in master.slide_layouts]} for master in deck.slide_masters],
            'pages': [[info(s) for s in slide.shapes] for slide in deck.slides]}


def fill(shape, value):
    require(shape.has_text_frame, f'{shape.name} is not a text placeholder')
    # Keep paragraph and run formatting from the company example.
    frame = shape.text_frame
    lines = str(value).split('\n')
    for i, line in enumerate(lines):
        p = frame.paragraphs[i] if i < len(frame.paragraphs) else frame.add_paragraph()
        run = p.runs[0] if p.runs else p.add_run()
        for child in list(p._p):
            if child.tag in (qn('a:r'), qn('a:br'), qn('a:fld')) and child is not run._r:
                p._p.remove(child)
        run.hyperlink.address = None
        run.text = line
    for p in frame.paragraphs[len(lines):]:
        frame._txBody.remove(p._p)


def from_layout(deck, spec, base):
    layout = deck.slide_masters[spec.get('master', 0)].slide_layouts[spec['layout']]
    slide = deck.slides.add_slide(layout)
    for idx, value in spec['slots'].items():
        shape = slide.placeholders[int(idx)]
        if isinstance(value, dict):
            shape.insert_picture(str(base / value['image']))
        else:
            fill(shape, value)
    # PowerPoint hides latent footer placeholders on new slides by default.
    for ph in layout.placeholders:
        kind = ph.placeholder_format.type
        if kind in (PP_PLACEHOLDER.DATE, PP_PLACEHOLDER.FOOTER, PP_PLACEHOLDER.SLIDE_NUMBER):
            key = {PP_PLACEHOLDER.DATE: 'date', PP_PLACEHOLDER.FOOTER: 'footer',
                   PP_PLACEHOLDER.SLIDE_NUMBER: 'number'}[kind]
            if key in spec:
                slide.shapes.clone_placeholder(ph)
                fill(slide.placeholders[ph.placeholder_format.idx], spec[key])
    return slide


def fit(text, w, h, size, minimum, page):
    # Conservative Latin / full-width character advances in points.
    for pt in range(size, minimum - 1, -1):
        lines = 0
        for line in text.split('\n'):
            used = 0
            lines += 1
            for char in line:
                advance = pt * (1 if ord(char) > 255 else .33 if char in ' il.,:!' else .64)
                if used + advance > w * 69:
                    used = 0
                    lines += 1
                used += advance
        if lines * pt * 1.36 <= h * 72:
            return pt
    raise ValueError(f'Page {page} needs shorter text or a split: {text[:42]}')


def compose(deck, data, spec, base):
    slide = deck.slides.add_slide(deck.slide_layouts[6])
    n = len(deck.slides)
    theme = data.get('theme', {})
    accent = theme.get('accent', '00786D')
    ink = theme.get('ink', '142B3D')
    paper = theme.get('paper', 'FFFFFF')
    kind = spec['kind']
    dark = kind in ('cover', 'section')
    fg = paper if dark else ink
    muted = theme.get('light', 'C3DEDF') if dark else theme.get('muted', '526578')
    bg = slide.background.fill
    bg.solid()
    bg.fore_color.rgb = RGBColor.from_string(ink if dark else paper)

    def label(name, value, x, y, w, h, size, minimum, color=fg, bold=False, right=False):
        if not value:
            return
        box = slide.shapes.add_textbox(*map(Inches, (x, y, w, h)))
        box.name = name
        frame = box.text_frame
        frame.auto_size = MSO_AUTO_SIZE.NONE
        frame.word_wrap = True
        frame.vertical_anchor = MSO_ANCHOR.MIDDLE
        frame.margin_left = frame.margin_right = frame.margin_top = frame.margin_bottom = 0
        pt = fit(value, w, h, size, minimum, n)
        frame.text = value
        for p in frame.paragraphs:
            p.alignment = PP_ALIGN.RIGHT if right else PP_ALIGN.LEFT
            p.space_after = Pt(0)
            for r in p.runs:
                r.font.name = theme.get('font', 'Arial')
                r.font.size = Pt(pt)
                r.font.bold = bold
                r.font.color.rgb = RGBColor.from_string(color)

    label('Header', spec.get('header', data.get('header')), .7, .25, 10, .36, 13, 10, muted, True)
    logo = spec.get('logo', data.get('logo'))
    if logo:
        pic = slide.shapes.add_picture(str(base / logo), 0, 0, height=Inches(.4))
        if pic.width > Inches(1.7):
            pic.height = int(pic.height * Inches(1.7) / pic.width)
            pic.width = Inches(1.7)
        pic.left, pic.top = Inches(12.63) - pic.width, Inches(.23)
    if spec.get('showFooter', True):
        label('Footer', spec.get('footer', data.get('footer')), .7, 6.88, 10.8, .36, 11, 9, muted)
        if data.get('numbers', True):
            label('Page', str(n), 11.7, 6.88, .93, .36, 12, 10, muted, right=True)
    if dark:
        label('Title', spec['title'], .7, 1.35, 11.93, 2.7, 48, 30, bold=True)
        label('Subtitle', spec.get('body'), .73, 4.23, 11.8, 1.6, 23, 17, muted)
        return slide
    label('Title', spec['title'], .7, .73, 11.93, 1.22, 31, 22, bold=True)
    if kind == 'statement':
        label('Body', spec['body'], .7, 2.13, 11.6, 4.28, 26, 18, muted)
    elif kind == 'columns':
        items = spec['items']
        require(2 <= len(items) <= 3, 'Use two or three columns')
        step = 12.3 / len(items)
        for i, item in enumerate(items):
            x = .7 + i * step
            label('Heading', item['heading'], x, 2.32, step-.4, 1.05, 29, 18, accent, True)
            label('Detail', item['body'], x, 3.5, step-.4, 2.85, 19, 15)
    elif kind == 'metric':
        label('Value', spec['value'], .7, 2.13, 5.55, 4.2, 67, 36, accent, True)
        label('Context', spec['body'], 6.65, 2.13, 5.98, 4.2, 22, 16, muted)
    elif kind == 'table':
        rows = spec['rows']
        require(2 <= len(rows) <= 8 and 2 <= len(rows[0]) <= 6, 'Split dense tables')
        table = slide.shapes.add_table(len(rows), len(rows[0]), *map(Inches, (.7, 2.18, 11.93, 4.35))).table
        for i, row in enumerate(rows):
            require(len(row) == len(rows[0]), 'Inconsistent table width')
            for j, value in enumerate(row):
                cell = table.cell(i, j)
                cell.fill.solid()
                cell.fill.fore_color.rgb = RGBColor.from_string(ink if not i else paper)
                cell.vertical_anchor = MSO_ANCHOR.MIDDLE
                cell.text = str(value)
                pt = fit(cell.text, 11.93/len(row)-.22, 4.35/len(rows)-.11, 17, 12, n)
                for para in cell.text_frame.paragraphs:
                    for r in para.runs:
                        r.font.name = theme.get('font', 'Arial')
                        r.font.size = Pt(pt)
                        r.font.bold = i == 0
                        r.font.color.rgb = RGBColor.from_string(paper if not i else ink)
    elif kind in ('image', 'chart'):
        label('Comment', spec.get('body'), .7, 2.12, 3.65, 4.32, 20, 15, muted)
        if kind == 'image':
            photo = slide.shapes.add_picture(str(base / spec['image']), 0, 0)
            scale = min(Inches(7.9)/photo.width, Inches(4.4)/photo.height)
            photo.width, photo.height = int(photo.width*scale), int(photo.height*scale)
            photo.left, photo.top = Inches(8.65)-photo.width//2, Inches(4.3)-photo.height//2
        else:
            chart_data = CategoryChartData()
            chart_data.categories = spec['categories']
            for name, values in spec['series'].items():
                require(len(values) == len(spec['categories']), 'Mismatched chart series')
                chart_data.add_series(name, values)
            style = {'bar': XL_CHART_TYPE.BAR_CLUSTERED, 'line': XL_CHART_TYPE.LINE_MARKERS,
                     'column': XL_CHART_TYPE.COLUMN_CLUSTERED}[spec.get('style', 'column')]
            chart = slide.shapes.add_chart(style, *map(Inches, (4.7, 2.1, 7.9, 4.4)), chart_data).chart
            chart.has_legend = len(spec['series']) > 1
            chart.font.size = Pt(13)
            chart.font.name = theme.get('eastAsian', DEFAULT_FACE) if CJK.search(str(spec)) else theme.get('font','Arial')
            series = chart.series[0].format
            if spec.get('style') == 'line':
                series.line.color.rgb = RGBColor.from_string(accent)
            else:
                series.fill.solid()
                series.fill.fore_color.rgb = RGBColor.from_string(accent)
    else:
        raise ValueError(f'Unsupported slide kind {kind}')
    return slide


def build(source, output):
    data = json.loads(source.read_text(encoding='utf-8'))
    base = source.parent
    require(output.suffix.lower() == '.pptx', 'Output must be a .pptx file')
    pages = data['slides']
    require(pages, 'No slides specified')
    template = data.get('template')
    if template:
        original = (base / template).resolve()
        require(original != output.resolve(), 'Write to a new file, not the template')
        deck = open_template(original)
        if 'replace' in pages[0]:
            require(len(pages) == len(deck.slides), 'Include one entry per template page')
            for slide, page in zip(deck.slides, pages):
                for name, value in page['replace'].items():
                    matches = [s for s in slide.shapes if s.name == name]
                    require(len(matches) == 1, f'Expected one shape named {name}')
                    fill(matches[0], value)
        else:
            # Remove sample slide relationships, leaving all masters and layouts in place.
            for item in list(deck.slides._sldIdLst):
                deck.part.drop_rel(item.rId)
                deck.slides._sldIdLst.remove(item)
            for page in pages:
                from_layout(deck, page, base)
    else:
        deck = Presentation()
        deck.slide_width, deck.slide_height = Inches(40/3), Inches(7.5)
        for page in pages:
            compose(deck, data, page, base)
    face = data.get('theme', {}).get('eastAsian', None if template else DEFAULT_FACE)
    for slide, spec in zip(deck.slides, pages):
        if 'notes' in spec:
            slide.notes_slide.notes_text_frame.text = spec['notes']
        for run in slide._element.iter(qn('a:r')):
            if face and CJK.search(run.findtext(qn('a:t')) or ''):
                props = run.get_or_add_rPr()
                ea = props.find(qn('a:ea'))
                if ea is None:
                    ea = OxmlElement('a:ea')
                    props.insert_element_before(ea, 'a:cs', 'a:sym', 'a:hlinkClick', 'a:hlinkMouseOver', 'a:extLst')
                ea.set('typeface', face)
    # iOS Office Import requires an explicit notes master reference even when
    # the presentation relationship and all per-slide notes are already present.
    root = deck._element
    master = next((r for r in deck.part.rels.values() if r.reltype == RT.NOTES_MASTER), None)
    if master and root.find(qn('p:notesMasterIdLst')) is None:
        refs = OxmlElement('p:notesMasterIdLst')
        ref = OxmlElement('p:notesMasterId')
        ref.set(qn('r:id'), master.rId)
        refs.append(ref)
        root.insert_element_before(refs, 'p:handoutMasterIdLst', 'p:sldIdLst', 'p:sldSz', 'p:notesSz')
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=output.parent) as tmp:
        path = Path(tmp) / 'deck.pptx'
        deck.save(str(path))
        require(len(Presentation(str(path)).slides) == len(pages), 'Slide count changed')
        path.replace(output)
    return {'pptx': str(output), 'pages': len(pages)}


def render(path, directory):
    from PIL import Image
    # The preview must come from this exact export, never a stale PDF of the same name.
    require(path.suffix.lower() == '.pptx', 'Preview expects a PPTX')
    directory.mkdir(parents=True, exist_ok=False)
    copy = directory / 'slides.pptx'
    shutil.copyfile(path, copy)
    pdf = copy.with_suffix('.pdf')
    office = shutil.which('soffice') or shutil.which('libreoffice')
    mac = Path('/Applications/LibreOffice.app/Contents/MacOS/soffice')
    if office or mac.exists():
        with tempfile.TemporaryDirectory() as profile:
            env = os.environ.copy()
            if sys.platform == 'darwin' and not env.get('FONTCONFIG_FILE'):
                config = Path(profile) / 'fonts.conf'
                config.write_text('<fontconfig><dir>/System/Library/Fonts</dir><dir>/Library/Fonts</dir>'
                                  '<dir>~/Library/Fonts</dir><cachedir>~/Library/Caches/fontconfig</cachedir></fontconfig>')
                env['FONTCONFIG_FILE'] = str(config)
            subprocess.run([office or str(mac), '-env:UserInstallation=' + Path(profile).as_uri(),
                            '--headless', '--convert-to', 'pdf', '--outdir', str(directory), str(copy)],
                           env=env, check=True, timeout=90, stdout=subprocess.PIPE)
    elif sys.platform == 'darwin' and Path('/Applications/Keynote.app').exists():
        script = """on run argv
        set src to POSIX file (item 1 of argv)
        set dst to POSIX file (item 2 of argv)
        tell application "Keynote"
            set d to open src
            try
                export d to dst as PDF
            on error errText
                close d saving no
                error errText
            end try
            close d saving no
        end tell
        end run"""
        subprocess.run(['osascript', '-e', script, str(copy), str(pdf)], timeout=90, check=True)
    else:
        raise ValueError('No Office renderer found. The PPTX is unverified.')
    require(pdf.is_file(), 'PDF export failed')
    copy.unlink()
    subprocess.run(['pdftoppm', '-scale-to', '1280', '-png', str(pdf), str(directory/'page')], check=True, timeout=90)
    texts = subprocess.check_output(['pdftotext', '-enc', 'UTF-8', str(pdf), '-'], timeout=30).decode().split('\f')
    files = sorted(directory.glob('page-*.png'))
    deck = Presentation(str(path))
    require(len(files) == len(deck.slides), 'Preview page count differs from source')
    issues = []
    for i, (slide, file) in enumerate(zip(deck.slides, files)):
        text = ''.join(t.text or '' for t in slide._element.iter(qn('a:t')))
        actual = texts[i] if i < len(texts) else ''
        missing = Counter(CJK.findall(text)) - Counter(CJK.findall(actual))
        if missing or re.search('[□�]', actual + text):
            issues.append({'page': i+1, 'missingOrSubstituted': ''.join(missing)[:40]})
        with Image.open(file) as img:
            low, high = img.convert('L').getextrema()
            if low == high:
                issues.append({'page': i+1, 'empty': True})
    for start in range(0, len(files), 12):
        sheet = Image.new('RGB', (4*408, ((len(files[start:start+12])+3)//4)*250), '#dedede')
        for j, file in enumerate(files[start:start+12]):
            with Image.open(file) as img:
                img.thumbnail((400, 242))
                sheet.paste(img, (j%4*408+4, j//4*250+4))
        sheet.save(directory / f'overview-{start//12+1}.png')
    print(json.dumps({'preview': str(directory), 'pages': len(files), 'issues': issues}, ensure_ascii=False))
    return int(bool(issues))


def main():
    parser = argparse.ArgumentParser()
    sub = parser.add_subparsers(dest='action', required=True)
    for name in ('inspect', 'build', 'preview'):
        cmd = sub.add_parser(name)
        cmd.add_argument('source', type=Path)
        if name != 'inspect':
            cmd.add_argument('output', type=Path)
        if name == 'build':
            cmd.add_argument('--preview', type=Path)
    args = parser.parse_args()
    if args.action == 'inspect':
        print(json.dumps(describe(open_template(args.source)), ensure_ascii=False))
    elif args.action == 'preview':
        return render(args.source.resolve(), args.output.resolve())
    else:
        print(json.dumps(build(args.source, args.output), ensure_ascii=False), flush=True)
        if args.preview:
            return render(args.output.resolve(), args.preview.resolve())


if __name__ == '__main__':
    try:
        sys.exit(main())
    except (KeyError, ValueError, IndexError, OSError, subprocess.SubprocessError) as error:
        sys.exit(f'{type(error).__name__}: {error}')
