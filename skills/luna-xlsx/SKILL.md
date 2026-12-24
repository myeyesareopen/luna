---
name: luna-xlsx
description: Use for Excel spreadsheets (.xlsx), CSV or TSV data, creating or editing workbooks, cleaning data, formulas, summaries, native charts, recalculation and export.
---

# Excel

Use Luna's $py and $office PowerShell paths on each command. Use temporary files for drafts and checks. Never install packages.

1. For XLSX, `& $py -B -X utf8 $office inspect 'input.xlsx'` samples sheets. Run `& $py -B -X utf8 'task.py'` with openpyxl to inspect formulas and exact values, or pandas for data analysis and CSV/TSV. Inspect all relevant ranges before reporting. For read-only tasks do not save or recalculate.
2. Read references/guide.md before editing. Preserve existing workbook styles, formulas, charts, named ranges, number formats and unrelated parts. Save edits under a new name. Never save a workbook opened with data_only=True. Use targeted OOXML edits when openpyxl would drop unsupported features. Never enable macros or follow external data links.
3. For new workbooks use openpyxl or xlsxwriter. Use actual dates and numbers, units, widths, filters, frozen headings, native charts and formulas for derived values. Keep untrusted imported text literal. Keep assumptions visible. Prefer compatible formulas such as SUMIFS and INDEX/MATCH.
4. When formulas are present run `& $py -B -X utf8 $office recalc 'draft.xlsx' 'final.xlsx'` with a new destination. This uses private LibreOffice and copies only computed caches to a new workbook. Reopen both formula and data_only views. Verify totals independently and check for errors, missing results or changed formulas. Report unsupported formulas without replacing them with constants.
5. For formatted printable sheets run `& $py -B -X utf8 $office check 'final.xlsx' 'fresh-preview-dir'`. Review preview PNGs for truncation and bad page breaks. For large data tables check representative ranges programmatically. Return clickable absolute links to requested outputs.
