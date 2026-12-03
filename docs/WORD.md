# Word in, Word out (and the real-Word check)

CourtHand reads a Word document and writes the court's formatted Word document and its PDF. On Windows, Microsoft
Word itself lays out the pages: it makes the PDF and the page numbers that the tables of contents and authorities
print. Plain setup steps for Windows: [windows/README.md](../windows/README.md).

## The commands

```sh
fb word starter <alias> <doctype> <starter.docx> [--sample <INPUT.md>]
fb word format  <alias> <doctype> <filled-in.docx> <formatted.docx> [--judge <slug> [--paper memorandum|opposition|reply] [--allow-unverified]] [--keep-md]
fb word pdf     <in.docx> <out.pdf>
```

- `starter` writes a Word file to fill in: a short note, the **case details table** and the doc type's sample text
  below a line that reads "Write your filing below this line." It is made from a fictional sample when the doc type
  has one (an `INPUT` with no `FILED-EXAMPLE` of the same id), so it carries no real party's name. `--sample` picks
  another markdown file. It never writes over an existing file.
- `format` reads the table back as the frontmatter and everything below the line as the body, renders it with the doc
  type's docx engine (with `--judge`, on the judge's layout, as `fb build --judge` does) and writes `formatted.docx`
  and `formatted.pdf`. `--keep-md` also writes `formatted.md`, the markdown it rendered.
- `pdf` makes the PDF of any .docx with the converter below.

## The case details table

A two-column table whose first row is `Field | Value`. Everything above it is ignored.

- **Field** is a path into the frontmatter: names separated by spaces, and a number for the n-th item of a list.
  `caption 2 designation` is the `designation` of the second entry of `caption`.
- **Value**: each paragraph (Enter) or line break (Shift+Enter) is one line. `(blank line)` is an empty line, which
  a caption uses for spacing (Word drops an empty paragraph). An empty box leaves the value out, except where the
  doc type's samples have the field: there it is kept empty (some templates require the field to be present).
- The **shape** of each value comes from the doc type's samples (all of its `INPUT-*.md`, merged): a field the samples
  write as a list stays a list even with one line; `yes`/`no` become true/false where the sample has a true/false; a
  number where the sample has a number; a multi-line text value keeps its lines. A field the samples do not have is
  text, or a list when it has several lines.

## The body

Pandoc reads the Word file (`--from=docx`) and `lib/word/from-word.lua` writes the body with the doc type's own
markdown reader as the writer (`pandoc-from`, `docxref.rs`), less raw markup and attributes, so what that reader would
change (`--` into a dash, a typed `(a)` into a list) is escaped. Word's curly quotes are kept as they are. Paragraphs
that hold only spaces are dropped.

Write the filing in Word as the doc type's README asks of markdown: Word's Heading styles for headings (Heading 1 =
`#`), Word footnotes, italics where italics belong, block quotes as indented "Block Text" or "Quote" paragraphs. Do not
type what the template adds (caption, signature block, tables of contents and authorities, certificates). A citation
the table of authorities should list is a Word hyperlink to `toa:<key>` (Insert > Link, address `toa:iqbal`), with
`<key>` a row `authorities <key> ...` of the table.

## The PDF converter

`fb render --engine docx` and `fb word` make the PDF with `FB_PDF=word` (Microsoft Word, through
`tools/word/word-pdf.ps1`) or `FB_PDF=soffice` (LibreOffice). Unset: Word on Windows, LibreOffice elsewhere.

`tools/word/word-pdf.ps1` starts a hidden Word of its own (macros off, no dialogs), opens a private copy of the file
read-only, exports the PDF and closes without saving; it quits Word only if nothing else is open in that instance, so
Word windows you have open are never touched. For the multi-pass builds (`docxpass.rs`) it also writes each bookmark's
page and line top as Word lays it out (`<pdf>.dests.tsv`), which stands in for the named destinations LibreOffice
writes (needle kind `D`, the caption's `)` column). On Windows the page numbers in the tables are therefore Word's own.

## The round-trip proof

`tools/word-roundtrip.sh <doc-dir>...` takes each `INPUT-*.md`, makes a starter from it, formats that starter, and
compares the PDF with a straight render of the markdown: same page count, same words in the same order.

On 2026-12-03, over one doc folder in six that has a Word template (164 folders, 77 samples): see the PR for the
latest run. The differences that remain are edge cases of the markdown samples, not of Word:

- a template that counts the words of the markdown source itself (`dc-circuit/court-of-appeals`,
  `texas/state/court-of-civil-appeals`) gets a count a few words different, because the markdown is written again
  (list markers and escapes are counted as words there);
- a numbered list inside a block quote comes back as a list without the quote's indent;
- a raw HTML block in the sample is dropped (a template marker such as `<!--signature-->` or `<!--unnumbered-->` is kept: the starter shows it as text, and `format` reads it back);
- nested straight quotes the sample's own reader paired oddly (`"Court's ... complaint "in the face`).

## The real-Word check (W0 to W5)

`tools/check-word.sh` (from davidawad/formbook PR 27) opens each `OUTPUT-*.docx` in Word, has Word make the PDF and
checks it against `OUTPUT-*.typst.pdf`: W0 opens and exports, W1 page count, W2 page-1 baselines within 1.5 pt, W3
pleading line numbers on **every** page once each, above the bottom margin and clear of the text, W4 no fallback font,
W5 text within 10%.

| Where | Mode | How |
|---|---|---|
| Windows (Git Bash) | `windows` (default there) | `tools/word/word-pdf.ps1`, Word's COM interface |
| macOS, licensed Word | `applescript` (default there) | Word's AppleScript `save as` PDF |
| macOS, unlicensed Word | `print-pdf` | File > Print > Save as PDF; refuses to run while Word is open, so it never closes your documents |
| anywhere | `libreoffice` | LibreOffice stands in for Word: tests the harness, not Word |

`tools/check-word-selftest.sh` (`FORMBOOK_WORD_MODE` picks the mode) passes a control and catches four mutants: a
corrupt document (W0), shifted lines (W1/W2), a missing pleading number (W3) and the numbers pushed over the text (W3).

GitHub's Windows machines have no Word, so CI (`.github/workflows/word-windows.yml`) builds `fb` on Windows and runs
`fb word` end to end and the round trip with LibreOffice making the PDF. The Word check itself runs on a computer
with Word.
