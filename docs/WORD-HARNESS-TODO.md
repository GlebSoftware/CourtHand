# Word harness: parked

Status: **parked**. Do not merge into `master` until the rest of the build-out (judge layer, upstream sync, court
coverage) is done. Pick this up after that.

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
2. **Rebase onto current `master`** and re-render the touched folders on all three engines; the outputs here were
   rendered by the PR author, not by us.
3. **Same gutter bug, not fixed in the PR:** `calsuperct/complaint`, `calsuperct/motion-brief` and `calsuperct-sandiego/*`
   still use `w:framePr w:x="0"`. Apply the DrawingML anchor fix there too.
4. **Open Word-only failures reported in the PR:**
   - `waed/motion-brief`: W1 page count 12 vs 15; W4 font fallback to Cambria (font not vendored).
   - `caeb/motion-brief`: W1 page count 20 vs 19.
   - `cand/proposed-order-4`: W2 baseline off by 2.0 pt.
   - Kansas complaint, Western District and Georgia: W1 page-count mismatches (left in "report" mode, not "gate").
5. **Review findings on the PR (CodeRabbit) to fix:**
   - `oknb-adversary-complaint.lua`: multi-line footnotes truncated; nested list blocks dropped.
   - `oknb-motion-brief.lua`: `response_days` not validated; nested items under List Alpha dropped.
   - `check-word.sh`: pleading numbers checked on page 1 only, and only the left edge for collisions; `killall
     "Microsoft Word"` closes the user's unrelated Word windows.
   - `gamd-complaint.lua`: one `)` marker per party name, not per wrapped line.
6. **It needs a Mac with Microsoft Word.** It cannot run in CI or on Linux. Decide where it runs (a local Mac, or a
   macOS runner with Word licensed) before making it a gate.
7. Run `cargo test --manifest-path tools/fb/Cargo.toml`, `just lint`, `sh tools/check.sh <dir> --engine docx` and
   `sh tools/check-word-selftest.sh` green before merging.
