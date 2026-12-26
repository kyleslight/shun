import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from zipfile import ZipFile

from pptx import Presentation
from pptx.util import Inches

TOOL = Path(__file__).resolve().parents[1] / 'resources/plugins/presentations/deck.py'


class Presentations(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.base = Path(tmp.name)
        self.source = self.base / 'source.json'
        self.output = self.base / 'slides.pptx'

    def build(self, slides, **params):
        self.source.write_text(json.dumps(dict(slides=slides, **params)))
        subprocess.run([sys.executable, TOOL, 'build', self.source, self.output], check=True)
        return Presentation(self.output)

    def test_editable(self):
        deck = self.build([
            dict(kind='cover', title='团队计划', showFooter=False),
            dict(kind='chart', title='变化', categories=['甲', '乙'], series={'金额': [5, 7]}, style='line'),
            dict(kind='table', title='数据', rows=[['项目', '金额'], ['甲', 5]]),
            dict(kind='metric', title='进度', value='75%', body='已完成', notes='来源'),
        ], footer='内部')
        self.assertEqual(deck.slides[1].shapes[-1].chart.series[0].values, (5, 7))
        self.assertEqual(deck.slides[2].shapes[-1].table.cell(1, 0).text, '甲')
        self.assertNotIn('内部', deck.slides[0]._element.xml)
        self.assertIn('a:ea', deck.slides[2]._element.xml)
        self.assertEqual(deck.slides[3].notes_slide.notes_text_frame.text, '来源')

    def test_fixed(self):
        original = self.build([dict(kind='cover', title='Sample')], header='Brand A', footer='Confidential')
        path = self.base / 'sample.pptx'
        original.save(path)
        before = path.read_bytes()
        deck = self.build([dict(replace={'Title': '年度报告'})], template=path.name)
        self.assertEqual(path.read_bytes(), before)
        self.assertEqual([s.text for s in deck.slides[0].shapes], ['Brand A', 'Confidential', '1', '年度报告'])
        self.assertTrue(deck.slides[0].shapes[-1].text_frame.paragraphs[0].runs[0].font.bold)

    def test_master(self):
        original = Presentation()
        original.slide_width = Inches(10)
        original.slides.add_slide(original.slide_layouts[0]).shapes.title.text = 'Sample text'
        path = self.base / 'company.pptx'
        original.save(path)
        info = json.loads(subprocess.check_output([sys.executable, TOOL, 'inspect', path]))
        self.assertEqual(info['inches'], [10, 7.5])
        deck = self.build([dict(layout=1, slots={'0':'Plan', '1':'Brief'}, footer='Brand B', number='9')],
                          template=path.name)
        self.assertEqual(deck.slide_width, Inches(10))
        self.assertEqual(deck.slides[0].placeholders[11].text, 'Brand B')
        self.assertEqual(deck.slides[0].placeholders[12].text, '9')
        self.assertNotIn('Sample text', deck.slides[0]._element.xml)
        with ZipFile(path) as src, ZipFile(self.output) as result:
            for name in src.namelist():
                if name.startswith(('ppt/slideMasters/', 'ppt/slideLayouts/', 'ppt/theme/')):
                    self.assertEqual(src.read(name), result.read(name))

    def test_overflow_preserves_existing_output(self):
        self.build([dict(kind='section', title='Prior')])
        before = self.output.read_bytes()
        with self.assertRaises(subprocess.CalledProcessError):
            self.build([dict(kind='section', title='标题'*120)])
        self.assertEqual(self.output.read_bytes(), before)


if __name__ == '__main__':
    unittest.main()
