---
name: luna-pdf
description: Use for PDF reading, text and table extraction, creating PDFs, splitting, merging, rotating pages, filling AcroForms and checking PDF output or conversions.
---

# PDF

Use Luna's PowerShell paths $py and $office with each command. Use a fresh temporary folder for scripts and checks. No external converters or online services.

1. `& $py -B -X utf8 $office inspect 'source.pdf'` samples text and form field names. Read all requested pages with pypdf or pdfplumber, including tables as needed. Empty extracted text can mean scanned pages. Render relevant pages with pypdfium2 for visual review if allowed. Never invent missing text. Respect password protection. Read-only work must not create files.
2. Read references/guide.md for working examples. Run `& $py -B -X utf8 'task.py'`. Use pypdf for page operations and AcroForms, preserving field names and checking appearances. Use ReportLab Platypus for flowing content with native searchable text. Embed a suitable TrueType font for each language. For Chinese without a suitable font use the bundled ReportLab UnicodeCIDFont('STSong-Light') and verify glyphs. For Word, Excel or slides to PDF use the matching Luna skill's check command and copy preview.pdf.
3. Save a separate output. Reopen with PdfReader, check page count, order, text and fields. Run `& $py -B -X utf8 $office check 'output.pdf' 'fresh-preview-dir'`. Inspect page PNGs for missing glyphs, clipped tables, empty fields, unintended rotation and blank pages. Correct and repeat as needed. Link only requested deliverables using absolute Markdown paths.
