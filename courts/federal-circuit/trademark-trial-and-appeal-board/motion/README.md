# TTAB: motion (typst + docx)

Doc type `motion` under the Trademark Trial and Appeal Board (`court` ttab): a motion in an inter partes proceeding (consented or contested motion to extend, suspend or reopen, and similar), with the Board caption, numbered or plain paragraphs, an optional reset schedule, the signature block and the certificate of service. Built on the `answer` template (same caption, measurements, signature and certificate code, copied so the folder is self-contained); the only addition is the reset schedule. Exemplars: [usage/SOURCE.md](usage/SOURCE.md).

## Status

| Item | State |
|---|---|
| Exemplars | five filers, both sides, 2015-2026 (Fross Zelnick + DLA Piper joint; Brand & Branch; Greenberg Traurig; Miles & Stockbridge; ESTTA consent form). See `usage/SOURCE.md` |
| Samples | `INPUT-motion-2.md` (Oaklandish transcription: lettered headings, titled reset schedule, 4 pages) |
| Render | `fb render-filing <this dir> <md> <pdf>`; `fb render --engine docx <this dir> <md> <docx.pdf>` |
| Pages reviewed | every page of `OUTPUT-motion-2.typst.pdf` (4) and its docx text layout, 2026-12-17 |
| Check gates, selftest, LaTeX | not built (as for `answer`); `fb check` not run |

## Markdown contract

Same as `../answer/README.md` (kind, proceeding_number, matter, plaintiff, defendant, title, signature, service), plus:

```yaml
schedule_heading: "Proposed Trial Schedule"   # optional, centered bold above the rows
schedule:                                      # optional; set after the body, kept with the signature block
  - { event: "Time to Answer", date: "January 20, 2027" }
  - { event: "Deadline for Discovery Conference", date: "February 19, 2027" }
```

Event names follow the Board's trial order (TBMP § 509.02: a consented motion to extend the time to answer specifies the new answer date and every later date to be reset). Rows are single-spaced, event at the paragraph indent, date flush right (typst `h(1fr)`; docx right tab at the margin).

## Rules applied

| Requirement | Source | Template |
|---|---|---|
| Consented motion: stipulation signed by both, or a motion stating the other side's consent | TBMP §§ 502.01, 509.02 | body text states consent; one signature block |
| Extension of time to answer specifies the new answer date and all reset dates | TBMP § 509.02 | `schedule` |
| `/Name/` e-signature, name and capacity below | 37 C.F.R. § 2.193(c)(1), (d) | `signature.esign`, `name`, `title` |
| Certificate of service by email | 37 C.F.R. § 2.119(a), (b) | `service` (own page) |
| Form: 11 pt minimum, double-spaced | 37 C.F.R. § 2.126(a)(1) | 12 pt, 27.6 pt pitch (as `answer`) |

## Known limits

- One signature block. A joint stipulation (two counsel signing, -1) is not modeled.
- ESTTA's own consent-motion form (-5) needs no attached paper; this template is for when a paper is wanted.
- No `checks.yaml`, selftest or LaTeX engine.
