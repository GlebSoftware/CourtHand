# Word harness: to-do

Status: **built out for Windows** on the branch `word-harness-windows` (2026-12-03): Word in, Word out (`fb word`),
Word as the PDF converter on Windows, the real-Word check on Windows, a setup script and a small app for Windows.
How it works: [WORD.md](WORD.md). What is done and what is left is marked below.

## What this branch carries

A copy of upstream [davidawad/formbook PR 27](https://github.com/davidawad/formbook/pull/27) by ydax (Davis Jones),
commit `e1d9d80e`, applied on top of this fork's `master`. It is still open upstream (not merged as of 2026-12-03).

- `tools/check-word.sh`: opens each `OUTPUT-*.docx` in real Microsoft Word (macOS), exports a PDF, and checks it against
  `OUTPUT-*.typst.pdf`. Checks W0 to W5: opens and exports cleanly, page count, page-1 baseline within 1.5 pt, pleading
  line numbers in the gutter, silent font fallback, text completeness within 10%. Modes: `auto`, `applescript`,
  `print-pdf`.
- `tools/check-word-selftest.sh`: one control and three injected mutants (W0, W1/W2, W3).
- Fix for California superior court `proposed-order`: the pleading numbers used `w:framePr w:x="0"`, which Word draws
  over the rule and body text. Replaced with a DrawingML anchor.
- The last 8 binary `docx/reference.docx` files ported to text `docx/reference.xml`, with re-rendered outputs.

## To do before merging

1. **Watch upstream first.** If PR 27 merges upstream, drop this branch and take the change through the upstream sync
   instead. If it changes upstream, re-copy the final version.
2. **Rebase onto current `master`**: done (2026-12-03). Re-rendering the touched folders on all three engines: the
   docx outputs of the California superior court folders were re-rendered with item 3; the rest still carry the PR
   author's renders.
3. **Same gutter bug, not fixed in the PR:** done (2026-12-03) for `calsuperct/complaint`, `calsuperct/motion-brief` and
   `calsuperct-sandiego/*`: the pleading numbers are a DrawingML text box in the header, as in `proposed-order`. With
   a header, LibreOffice now draws the page rules from the top of the page (as on printed pleading paper), as it
   already did for `proposed-order`. Still to look at in Word: `canb`, `cacd` complaint, `casb`, `casd` and
   `caed` complaint also write `w:x="0"` frames.
4. **Open Word-only failures reported in the PR:**
   - `waed/motion-brief`: W1 page count 12 vs 15; W4 font fallback to Cambria (font not vendored).
   - `caeb/motion-brief`: W1 page count 20 vs 19.
   - `cand/proposed-order-4`: W2 baseline off by 2.0 pt.
   - Kansas complaint, Western District and Georgia: W1 page-count mismatches (left in "report" mode, not "gate").
5. **Review findings on the PR (CodeRabbit) to fix:**
   - `oknb-adversary-complaint.lua`: multi-line footnotes truncated; nested list blocks dropped.
   - `oknb-motion-brief.lua`: `response_days` not validated; nested items under List Alpha dropped.
   - `check-word.sh`: done (2026-12-03). Pleading numbers are checked on every page, and their right edge against the
     text; `print-pdf` mode refuses to run while Word is open instead of closing the user's windows; a fourth
     self-test mutant covers numbers pushed over the text.
   - `gamd-complaint.lua`: one `)` marker per party name, not per wrapped line.
6. **Where it runs:** done (2026-12-03). It runs on Windows with Word (`--mode windows`, Word's COM interface) as well
   as on a Mac, and `--mode libreoffice` runs the harness and its self-test anywhere (not a Word check). GitHub's
   Windows machines have no Word, so CI (`word-windows.yml`) covers `fb word` on Windows with LibreOffice; the Word
   check stays a local run on a computer with Word until there is a runner with licensed Word.
7. Run `cargo test --manifest-path tools/fb/Cargo.toml`, `just lint`, `sh tools/check.sh <dir> --engine docx` and
   `sh tools/check-word-selftest.sh` green before merging.

## Added on 2026-12-03 (Windows build-out)

8. **Test on a Windows computer with Word** (not possible from the cloud): run `windows/Install CourtHand.cmd`, then
   `bash tools/check-word.sh --pleading-all` and `bash tools/check-word-selftest.sh` from Git Bash, and
   `tools/word-roundtrip.sh` on a few folders with `FB_PDF=word` (Word's pagination can differ from LibreOffice's,
   so a page count may differ there; that is what W1 is for).
9. **Word's bookmark places** (`word-pdf.ps1 -Dests`) stand in for LibreOffice's named destinations in the multi-pass
   builds: check a caption with a `)` column (`xdoc` courts) in Word.
