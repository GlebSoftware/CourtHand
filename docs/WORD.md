# Microsoft Word: the PDF converter and the real-Word check

The docx engine's output is a Word file, and the court reads what Word prints. On Windows, Microsoft Word itself can
make the PDF and the page numbers that the tables of contents and authorities print, and `tools/check-word.sh` checks
every docx sample against Word's own layout.

## The PDF converter

`fb render --engine docx` makes the PDF with `FB_PDF=word` (Microsoft Word, through `tools/word/word-pdf.ps1`) or
`FB_PDF=soffice` (LibreOffice). Unset: Word on Windows, LibreOffice elsewhere.

`tools/word/word-pdf.ps1` starts a hidden Word of its own (macros off, no dialogs), opens a private copy of the file
read-only, exports the PDF and closes without saving; it quits Word only if nothing else is open in that instance, so
Word windows you have open are never touched. For the multi-pass builds (`docxpass.rs`) it also writes each bookmark's
page and line top as Word lays it out (`<pdf>.dests.tsv`), which stands in for the named destinations LibreOffice
writes (needle kind `D`, the caption's `)` column). On Windows the page numbers in the tables are therefore Word's own.

fb runs natively on Windows (Git Bash, or PowerShell): paths come back without the `\\?\` prefix, tools are found as
`.exe`, and the LibreOffice profile is a `file:///C:/` URL.

## The real-Word check (W0 to W5)

`tools/check-word.sh` opens each `OUTPUT-*.docx` in Word, has Word make the PDF and checks it against
`OUTPUT-*.typst.pdf`: W0 opens and exports, W1 page count, W2 page-1 baselines within 1.5 pt, W3 pleading line
numbers on **every** page once each, above the bottom margin and clear of the text, W4 no fallback font, W5 text within
10%.

| Where | Mode | How |
|---|---|---|
| Windows (Git Bash) | `windows` (default there) | `tools/word/word-pdf.ps1`, Word's COM interface |
| macOS, licensed Word | `applescript` (default there) | Word's AppleScript `save as` PDF |
| macOS, unlicensed Word | `print-pdf` | File > Print > Save as PDF; refuses to run while Word is open, so it never closes your documents |
| anywhere | `libreoffice` | LibreOffice stands in for Word: tests the harness, not Word |

`tools/check-word-selftest.sh` (`FORMBOOK_WORD_MODE` picks the mode) passes a control and catches four mutants: a
corrupt document (W0), shifted lines (W1/W2), a missing pleading number (W3) and the numbers pushed over the text (W3).

GitHub's Windows machines have no Word, so CI (`.github/workflows/word-windows.yml`) builds `fb` on Windows and renders
a docx sample end to end with LibreOffice making the PDF. The Word check itself runs on a computer with Word.

## California superior court: the pleading numbers

The pleading line numbers were absolutely positioned frames (`w:framePr`) at `w:x="0"`. Word draws those over the
text's left edge, which LibreOffice does not. They are now one text box in the page header (DrawingML, anchored to the
page), which Word and LibreOffice both place in the left margin, on every page.
