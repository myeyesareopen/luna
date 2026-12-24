"""Exercise the same archive and helper shipped by NSIS, without system Python, Node or Office."""
import json
import os
from pathlib import Path
import subprocess
import tempfile
from zipfile import ZipFile

from office_setup import ARCHIVE, SPEC, verified


def exercise(runtime, work):
    system = Path(os.environ["SystemRoot"])
    env = {k: os.environ[k] for k in ("SystemRoot", "USERPROFILE", "APPDATA", "LOCALAPPDATA", "TEMP", "TMP")}
    env["PATH"] = os.pathsep.join(map(str, (system / "System32", system)))
    py = runtime / "python/python.exe"

    def run(*args, success=True):
        cmd = [py, "-B", "-X", "utf8", *args]
        proc = subprocess.run(cmd, env=env, cwd=work, capture_output=True, timeout=220, encoding="utf-8")
        if (proc.returncode == 0) != success:
            raise RuntimeError(f"{args[0]}: {proc.stdout}\n{proc.stderr}")
        return proc.stdout

    def office(*args):
        return json.loads(run(SPEC / "office.py", *args))

    run("-c", """
import shutil, pandas, pdfplumber, pypdfium2, xlsxwriter, cryptography, reportlab
assert not any(map(shutil.which, ('python','node','soffice')))
from docx import Document
doc = Document()
doc.add_heading('Luna 办公测试', 0)
doc.add_paragraph('第一段')
doc.add_table(rows=1, cols=1).cell(0,0).text='123'
doc.save('draft.docx')
doc = Document('draft.docx')
doc.add_paragraph('第二段')
doc.save('报告.docx')
from openpyxl import Workbook
book = Workbook()
sheet = book.active
sheet.title = '数据'
sheet.append(['金额','合计'])
sheet.append([12,'=SUM(A2:A3)'])
sheet.append([23,'=IF(B2=35,"OK","FAIL")'])
book.create_sheet('summary')['A1']="='数据'!B2*2"
book.save('draft.xlsx')
sheet['A4']='=1/0'
book.save('bad.xlsx')
from reportlab.pdfgen.canvas import Canvas
from pypdf import PdfReader, PdfWriter
c = Canvas('source.pdf')
c.drawString(72, 720, 'Invoice 456')
c.showPage()
c.save()
out = PdfWriter()
out.append('source.pdf')
out.append('source.pdf')
out.pages[1].rotate(90)
out.write('合并.pdf')
""")
    (work / "slides.cjs").write_text("""
const Pptx = require('pptxgenjs');
require('docx');
const deck = new Pptx();
deck.layout = 'LAYOUT_WIDE';
deck.addSlide().addText("项目进度", {x:1,y:1,w:6,h:1,fontSize:32,fontFace:"Microsoft YaHei"});
deck.addSlide().addText("Luna 35", {x:1,y:2,w:5,h:1,fontSize:28});
deck.writeFile({fileName:'draft.pptx'}).catch(e=>{console.error(e);process.exitCode=1;});
""", encoding="utf-8")
    run(SPEC / "office.py", "node", "slides.cjs")
    run("-c", """
from pptx import Presentation
from pptx.util import Inches
deck = Presentation("draft.pptx")
deck.slides[1].shapes[0].text = 'Luna 70'
deck.save('演示.pptx')
for x in [1,13]:
    deck.slides[0].shapes.add_textbox(Inches(x), Inches(1), Inches(3), Inches(1)).text='bad'
deck.save('overlap.pptx')
""")
    assert len(office("inspect", "overlap.pptx")["warnings"]) >= 2
    assert "第二段" in office("inspect", "报告.docx")["text"]
    assert "Luna 70" in office("inspect", "演示.pptx")["text"][1]
    assert "Invoice 456" in office("inspect", "合并.pdf")["text"][1]
    assert office("inspect", "draft.xlsx")["sheets"][0]["name"] == "数据"
    print("Offline Office: creation, editing, text and layout checks OK", flush=True)
    assert office("recalc", "draft.xlsx", "表格.xlsx")["formulas"] == 3
    run("-c", """
from openpyxl import load_workbook
data = load_workbook("表格.xlsx", data_only=True)
assert data.active['B2'].value == 35 and data.active['B3'].value == "OK"
assert data['summary']['A1'].value == 70
assert load_workbook("表格.xlsx").active['B2'].value == '=SUM(A2:A3)'
""")
    run(SPEC / "office.py", "recalc", "bad.xlsx", "error.xlsx", success=False)
    assert not (work / "error.xlsx").exists()
    print("Offline Office: formula caches, error handling OK", flush=True)
    for name, count in (("演示.pptx", 2), ("报告.docx", 1), ("表格.xlsx", 2), ("合并.pdf", 2)):
        # Codex often stages previews in a long per-task scratch directory.
        folder = "luna-office-" + "0" * 32 + "/" + name + "-预览"
        result = office("check", name, folder)
        assert not result["warnings"] and result["pages"] == count, result
        assert len(list((work / folder).glob("*.png"))) == count
        if name.endswith(".pptx"):
            assert "项目进度" in office("inspect", folder + "/preview.pdf")["text"][0]
        print(f"Offline Office: {name} rendered {count} pages OK", flush=True)


if __name__ == "__main__":
    if not verified():
        raise ValueError("Invalid archive")
    with tempfile.TemporaryDirectory(prefix="Luna Office 测试 ") as temp:
        runtime = Path(temp) / "runtime"
        with ZipFile(ARCHIVE) as archive:
            archive.extractall(runtime)
        exercise(runtime, Path(temp))
