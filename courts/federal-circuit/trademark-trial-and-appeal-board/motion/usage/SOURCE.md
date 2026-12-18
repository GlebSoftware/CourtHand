# Exemplar sources: motion

Public filings from the Board's own docket (TTABVUE, https://ttabvue.uspto.gov/). Each file was fetched from its URL below on 2026-12-17 and committed unchanged (complete ESTTA PDF: page 1 is the ESTTA cover sheet, the rest is the filer's attachment, except -5, which is the ESTTA-generated consent form with no attachment). Visual reference for open choices only; the rules in `../../rules.md` and TBMP §§ 502, 509, 510 decide content.

| File | Filer (counsel) | Proceeding | Paper, date filed | ESTTA | Source | sha256 prefix |
|---|---|---|---|---|---|---|
| `FILED-EXAMPLE-motion.pdf` | John P. Margiotta, Fross Zelnick Lehrman & Zissu (opposer) and Michael A. Geller, DLA Piper (applicant), joint | *We Are Happy, LLC v. Happi Co.*, Opp. No. 91287571 | Consented Motion to Suspend for Settlement (60 days), 2026-06-29; entry 37 | ESTTA1555204 | https://ttabvue.uspto.gov/ttabvue/ttabvue-91287571-OPP-37.pdf | 458121ec |
| `FILED-EXAMPLE-motion-2.pdf` | Shabnam Malek, Brand & Branch LLP, for Applicant Oaklandish, LLC | *Athletics Investment Group LLC v. Oaklandish, LLC*, Opp. No. 91246608 | Consent Motion for Suspension for Settlement (90 days) with status report and reset schedule, 2020-11-25; entry 19 | ESTTA1098042 | https://ttabvue.uspto.gov/ttabvue/ttabvue-91246608-OPP-19.pdf | 6d236272 |
| `FILED-EXAMPLE-motion-3.pdf` | Roman Fayerberg, Greenberg Traurig, for Applicant ATPI Limited | *ATP Tour, Inc. v. ATPI Limited*, Opp. No. 91201753 | Consented Motion for Suspension for Settlement (180 days, before answer), 2015-06-03; entry 30 | ESTTA675883 | https://ttabvue.uspto.gov/ttabvue/ttabvue-91201753-OPP-30.pdf | 5bf0932c |
| `FILED-EXAMPLE-motion-4.pdf` | David R. Schaffer, Miles & Stockbridge, for Respondent DefendTex Pty Ltd | *FN Herstal SA v. DefendTex Pty Ltd*, Opp. No. 91248891 | Stipulated Consent Motion for 30-Day Suspension and extension of time to answer, 2021-07-19; entry 41 | ESTTA1147455 | https://ttabvue.uspto.gov/ttabvue/ttabvue-91248891-OPP-41.pdf | cb00a95e |
| `FILED-EXAMPLE-motion-5.pdf` | Christopher Sylvain, for Applicant Jamara Holding BV | *reMarkable AS v. Jamara Holding BV*, Opp. No. 91300291 | ESTTA "Consent Motion to Extend" form (time to answer, 30 days, full reset schedule), 2025-11-20; entry 10 | ESTTA1478073 | https://ttabvue.uspto.gov/ttabvue/ttabvue-91300291-OPP-10.pdf | e382fe5f |

What they show (tier 2): the standard Board caption; a centered bold title naming the relief; the rule cited (37 C.F.R. § 2.117 for suspension); consent stated in the paper, either by a sentence naming the consenting attorney and date (-2) or "express consent of counsel of record" (-3), or by both counsel signing (-, a stipulation; TBMP § 509.02 allows either); a reset schedule in the trial-order event names, event left and date right (-2, -5); "not made for purposes of delay" (-2, -4); signature forms `/Name/`, `/s/ Name`, `By: /Name/`; a certificate of service by email naming each recipient.

-5 is the alternative to an attached paper: ESTTA's own consent-motion form, which computes the reset schedule itself (TBMP § 509.02; ESTTA tips).

Samples: `INPUT-motion-2.md` transcribes -2 (the filer's text and typos kept). The others have no INPUT; they are tier-2 references.
