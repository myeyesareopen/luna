"""Local Office command-line tools. Invoke with Luna's isolated embedded Python."""
import argparse
from contextlib import contextmanager
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import uuid
from zipfile import ZipFile

ROOT = Path(sys.executable).parent.parent
FORMATS = (".docx", ".pptx", ".xlsx", ".pdf")


@contextmanager
def scratch(parent):
    # CPython 3.13 TemporaryDirectory uses a Windows ACL which excludes the
    # restricted Codex token. Inherit the selected workspace's ACL instead.
    parent = parent.resolve(strict=True)
    # LibreOffice creates deeply nested profile files. Keep this path short
    # even when the requested preview is nested in an agent's work folder.
    cwd = Path.cwd().resolve()
    if parent.is_relative_to(cwd):
        parent = cwd
    folder = parent / (".lo-" + uuid.uuid4().hex[:12])
    folder.mkdir()
    try:
        yield folder
    finally:
        if folder.is_dir() and folder.resolve() == folder and folder.parent == parent:
            shutil.rmtree(folder)


def inspect(path):
    if path.suffix.lower() == ".docx":
        from docx import Document
        doc = Document(path)
        return {"paragraphs": len(doc.paragraphs), "tables": len(doc.tables),
                "text": "\n".join(p.text for p in doc.paragraphs)[:6000],
                "rows": [[tuple(c.text[:160] for c in r.cells[:10]) for r in t.rows[:8]] for t in doc.tables[:4]]}
    if path.suffix.lower() == ".pptx":
        from pptx import Presentation
        deck = Presentation(path)
        return {"slides": len(deck.slides), "size": [deck.slide_width, deck.slide_height],
                "text": ["\n".join(s.text for s in slide.shapes if s.has_text_frame)[:800]
                         for i, slide in enumerate(deck.slides) if i < 20], "warnings": layout_warnings(deck)}
    if path.suffix.lower() == ".xlsx":
        import openpyxl
        book = openpyxl.load_workbook(path, read_only=True)
        try:
            return {"sheets": [{"name": s.title, "rows": s.max_row, "columns": s.max_column,
                                "sample": list(s.iter_rows(max_row=min(s.max_row or 5, 5),
                                                          max_col=min(s.max_column or 10, 10), values_only=True))}
                               for s in book.worksheets[:25]]}
        finally:
            book.close()
    from pypdf import PdfReader
    reader = PdfReader(path)
    return {"pages": len(reader.pages), "text": [p.extract_text()[:1000] for p in reader.pages[:8]],
            "fields": list(reader.get_fields() or {})[:100]}


def layout_warnings(deck):
    # Bounds are in EMUs. Intentional layers, rotations and groups still need visual review.
    warnings = []
    for page, slide in enumerate(deck.slides, 1):
        boxes = []
        for shape in slide.shapes:
            x, y, w, h = shape.left, shape.top, shape.width, shape.height
            if None in (x, y, w, h):
                continue
            if min(x, y, deck.slide_width - x - w, deck.slide_height - y - h) < -1000:
                warnings.append(f"slide {page}: {shape.name} outside slide")
            if shape.has_text_frame and shape.text.strip():
                for x1, y1, w1, h1, name in boxes:
                    dx = min(x + w, x1 + w1) - max(x, x1)
                    dy = min(y + h, y1 + h1) - max(y, y1)
                    if dx > 0 and dy > 0 and dx * dy > 0.05 * min(w * h, w1 * h1):
                        warnings.append(f"slide {page}: check text overlap {name} / {shape.name}")
                boxes.append((x, y, w, h, shape.name))
    return warnings


def preflight(source):
    # Allow ordinary hyperlinks, but don't send linked data or active documents to the converter.
    from defusedxml.ElementTree import fromstring
    with ZipFile(source) as z:
        if sum(i.file_size for i in z.infolist()) > 1024**3:
            raise ValueError("Office file expands beyond 1 GiB")
        for entry in z.namelist():
            name = entry.lower()
            if "vbaproject" in name or "/activex/" in name or "/externallinks/" in name:
                raise ValueError("Active content or external workbook")
            if name.endswith(".rels"):
                for rel in fromstring(z.read(entry)):
                    if rel.get("TargetMode") == "External" and not rel.get("Type", "").endswith("/hyperlink"):
                        raise ValueError("External data relationship")
            if name.endswith(".xml") and name.startswith(("xl/", "word/")):
                data = z.read(entry)
                pattern = r"\b(?:WEBSERVICE|RTD|DDE|DDEAUTO|CALL|REGISTER\.ID|INCLUDETEXT|INCLUDEPICTURE)\b"
                if re.search(pattern.encode(), data, flags=re.I):
                    for field in fromstring(data).iter():
                        if field.tag.split("}")[-1] in ("f", "definedName", "instrText", "fldSimple"):
                            code = (field.text or "") + " ".join(field.attrib.values())
                            if re.search(pattern, code, flags=re.I):
                                raise ValueError("External command or data field")


def convert(source, fmt, temp):
    preflight(source)
    profile = temp / "p"
    (profile / "user").mkdir(parents=True)
    (profile / "user/registrymodifications.xcu").write_text(
        '<oor:items xmlns:oor="http://openoffice.org/2001/registry">'
        '<item oor:path="/org.openoffice.Office.Common/Security/Scripting">'
        '<prop oor:name="MacroSecurityLevel" oor:op="fuse"><value>3</value></prop>'
        '<prop oor:name="DisableMacrosExecution" oor:op="fuse"><value>true</value></prop></item>'
        '<item oor:path="/org.openoffice.Office.Calc/Formula/Load">'
        '<prop oor:name="OOXMLRecalcMode" oor:op="fuse"><value>0</value></prop></item></oor:items>',
        encoding="utf-8")
    program = ROOT / "lo/program"
    # Isolate all conversions from a running LibreOffice and from the user's saved profile.
    system = Path(os.environ["SystemRoot"])
    env = {k: os.environ[k] for k in ("SystemRoot", "WINDIR", "USERPROFILE", "APPDATA",
                                      "LOCALAPPDATA", "ProgramData", "SystemDrive", "COMSPEC") if k in os.environ}
    env["PATH"] = os.pathsep.join(map(str, (program, system / "System32", system)))
    # Codex's workspace sandbox may not grant writes to the system temp directory.
    env.update(TEMP=str(temp), TMP=str(temp), TMPDIR=str(temp))
    # Keep both the source and converted filenames short, even with long CJK titles.
    local = temp / "i" / ("input" + source.suffix.lower())
    local.parent.mkdir()
    shutil.copyfile(source, local)
    args = ["-env:UserInstallation=" + profile.as_uri(), "--headless", "--nologo", "--nodefault",
            "--norestore", "--convert-to", fmt, "--outdir", str(temp), str(local)]
    # Start the headless engine directly. Its desktop launcher inherits shell-specific
    # state, and can exit before the engine starts in a Codex Windows session.
    for _ in range(2):
        proc = subprocess.run([program / "soffice.bin", *args], cwd=temp, env=env, capture_output=True,
                              timeout=180, creationflags=0x08000000)
        if proc.returncode != 81:  # First-use profile may request one normal restart.
            break
    result = temp / ("input." + fmt)
    if proc.returncode or not result.is_file() or not result.stat().st_size:
        raise RuntimeError(f"Conversion failed ({proc.returncode}): {(proc.stdout + proc.stderr)[-700:]!r}")
    return result


def preview(pdf, folder):
    import pypdfium2 as pdfium
    folder.mkdir(parents=True, exist_ok=False)
    warnings = []
    with pdfium.PdfDocument(pdf) as doc:
        pages = len(doc)
        for i in range(pages):
            page = doc[i]
            w, h = page.get_size()
            bitmap = page.render(scale=min(1.65, 1800 / max(w, h)))
            image = bitmap.to_pil().convert("RGB")
            if image.getextrema() == ((255, 255),) * 3:
                warnings.append(f"page {i+1}: blank")
            image.save(folder / f"page-{i+1:03}.png")
            bitmap.close()
            page.close()
    return {"pages": pages, "preview": str(folder), "warnings": warnings}


def check(source, out):
    if source.suffix.lower() == ".pdf":
        return preview(source, out)
    out.parent.mkdir(parents=True, exist_ok=True)
    with scratch(out.parent) as tmp:
        pdf = convert(source, "pdf", tmp)
        report = preview(pdf, out)
        shutil.copyfile(pdf, out / "preview.pdf")
    if source.suffix.lower() == ".pptx":
        from pptx import Presentation
        deck = Presentation(source)
        report["warnings"].extend(layout_warnings(deck))
        if report["pages"] != len(deck.slides):
            report["warnings"].append("Slide count differs from rendered page count. Check hidden slides.")
    return report


def recalc(source, dest):
    """Import only cached cell results from Calc. Preserve formulas, styles, drawings and all other parts."""
    from lxml import etree as xml
    from openpyxl import load_workbook
    from posixpath import normpath
    ns = "{http://schemas.openxmlformats.org/spreadsheetml/2006/main}"
    parser = xml.XMLParser(resolve_entities=False, no_network=True)
    total = 0
    with scratch(dest.parent) as tmp, ZipFile(source) as original:
        calculated = convert(source, "xlsx", tmp)
        values = load_workbook(calculated, read_only=True, data_only=True)
        try:
            rels = xml.fromstring(original.read("xl/_rels/workbook.xml.rels"), parser)
            targets = {r.get("Id"): normpath("xl/" + r.get("Target")) if not r.get("Target").startswith("/")
                       else r.get("Target")[1:] for r in rels}
            sheets = xml.fromstring(original.read("xl/workbook.xml"), parser).find(ns + "sheets")
            names = {targets[s.get("{http://schemas.openxmlformats.org/officeDocument/2006/relationships}id")]:
                     s.get("name") for s in sheets}
            staged = tmp / "cached-workbook.tmp"
            with ZipFile(staged, "w") as updated:
                for part in original.infolist():
                    data = original.read(part)
                    if part.filename in names and part.filename.startswith("xl/worksheets/"):
                        sheet = names[part.filename]
                        tree = xml.fromstring(data, parser)
                        cells = {f.getparent().get("r"): f.getparent() for f in tree.iter(ns + "f")}
                        if cells:
                            with ZipFile(calculated) as calc:
                                results = xml.fromstring(calc.read(values[sheet]._worksheet_path), parser)
                            for c in results.iter(ns + "c"):
                                addr = c.get("r")
                                if addr not in cells:
                                    continue
                                cell = cells.pop(addr)
                                kind, val = c.get("t", "n"), c.findtext(ns + "v")
                                if kind == "s":
                                    kind, val = "str", values[sheet][addr].value
                                if kind not in ("str", "b", "n") or (not val and kind != "str"):
                                    raise ValueError(f"{sheet}!{addr}: {val or 'no result'}")
                                cell.set("t", kind)
                                v = cell.find(ns + "v")
                                if v is None:
                                    v = xml.SubElement(cell, ns + "v")
                                v.text = val
                                total += 1
                            if cells:
                                raise ValueError(f"{sheet}: missing results {list(cells)[:5]}")
                            data = xml.tostring(tree, encoding="UTF-8", xml_declaration=True, standalone=True)
                    updated.writestr(part, data)
            with staged.open("rb") as src, dest.open("xb") as dst:
                shutil.copyfileobj(src, dst)
        finally:
            values.close()
    return {"formulas": total, "output": str(dest)}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="action", required=True)
    for name in ("inspect", "check", "recalc", "node"):
        cmd = commands.add_parser(name)
        cmd.add_argument("source", type=Path)
        if name in ("check", "recalc"):
            cmd.add_argument("output", type=Path)
        if name == "node":
            cmd.add_argument("args", nargs=argparse.REMAINDER)
    args = parser.parse_args()
    source = args.source.resolve(strict=True)
    ext = source.suffix.lower()
    if args.action == "node":
        if ext != ".cjs":
            parser.error("Use a .cjs script")
        env = {k: v for k, v in os.environ.items() if not k.startswith("NODE_")}
        env["NODE_PATH"] = str(ROOT / "node/node_modules")
        sys.exit(subprocess.call([str(ROOT / "node/node.exe"), str(source), *args.args], env=env))
    if ext not in FORMATS:
        parser.error("Expected .docx, .pptx, .xlsx or .pdf")
    if args.action == "inspect":
        result = inspect(source)
    elif args.action == "check":
        result = check(source, args.output.absolute())
    else:
        if ext != ".xlsx" or args.output.suffix.lower() != ".xlsx":
            parser.error("Expected source.xlsx new-file.xlsx")
        result = recalc(source, args.output.absolute())
    print(json.dumps(result, ensure_ascii=False, default=str))


if __name__ == "__main__":
    main()
