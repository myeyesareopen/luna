---
name: luna-docx
description: Use for Word documents (.docx), including creating a report, editing a template, reading text or tables, checking pagination, or exporting Word to PDF.
---

# Word

Use the PowerShell paths $py and $office supplied by Luna. Repeat the path assignments in each shell call. Keep scripts and checks in a fresh temporary folder. Never install tools.

1. For input, run `& $py -B -X utf8 $office inspect 'input.docx'` for a sample. Use python-docx to read all relevant paragraphs, tables, headers and footers. Read-only tasks stop after analysis.
2. Run `& $py -B -X utf8 'task.py'` with `from docx import Document`. Edit the source document in memory and save to a new file. Preserve sections, styles, runs, fields, comments, headers and layout. Avoid assigning paragraph.text when a paragraph has mixed formatting. For complex changes use lxml to edit only the relevant OOXML parts.
3. For new documents use named heading styles, native lists and tables, appropriate margins, page numbers on long reports, a font covering the language, and keep headings with the next paragraph. The bundled Node docx library is available via `& $py -B -X utf8 $office node 'build.cjs'`. Read references/guide.md for docx-js page, list and table rules.
4. Reopen the result and compare text and table values with the request. Run `& $py -B -X utf8 $office check 'report.docx' 'fresh-preview-dir'`. Review page PNGs for clipped tables, broken paragraphs, missing glyphs, awkward page breaks or blank pages. Fix and rerun into a new directory. For requested PDF export copy preview.pdf to the requested filename and use luna-pdf to check it. Deliver only requested files as clickable absolute Markdown links.
