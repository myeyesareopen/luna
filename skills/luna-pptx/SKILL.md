---
name: luna-pptx
description: Use for PowerPoint (.pptx) presentations, slide decks, pitch decks, editing slides or templates, extracting content and speaker notes, checking layout or exporting slides to PDF.
---

# PowerPoint

Use the absolute PowerShell paths $py and $office from Luna in each shell call. Work in a fresh temporary folder. No global dependencies.

1. For an existing presentation, run `& $py -B -X utf8 $office inspect 'input.pptx'` for a sample. Use python-pptx to read the full deck, including relevant tables, grouped shapes and notes. Stop here for read-only analysis.
2. Plan one message per slide and an order that supports the audience's decision. Respect the requested slide count, language, facts and branding. With a template preserve master, layouts, fonts and unaffected elements. Edit with `from pptx import Presentation` using `& $py -B -X utf8 'edit.py'` and save a separate file.
3. For new decks read references/guide.md. Run `& $py -B -X utf8 $office node 'build.cjs'` with `const PptxGenJS = require('pptxgenjs'); const deck = new PptxGenJS(); deck.layout = 'LAYOUT_WIDE';` and finish with `await deck.writeFile({fileName: output})` in an async function. Use editable text, tables and native charts. Reserve margins, allow for CJK wrapping, and use consistent typography and readable contrast. Do not flatten slides to pictures.
4. Run `& $py -B -X utf8 $office check 'deck.pptx' 'fresh-preview-dir'` on every final version. It renders all slides to PNG and preview.pdf and flags off-slide objects and possible text overlaps. Compare slide count, text and values. Inspect every PNG for overflow, accidental overlap, clipped glyphs, unreadable labels or alignment issues. Fix the source and rerender into a fresh folder. Disclose any review you could not perform. Only link the requested final files using absolute Markdown paths.
