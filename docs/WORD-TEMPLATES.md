# Word templates (.dotx)

A Word template for each court filing that has a Word engine, set to the court's rules, and one for each judge whose
standing order the repo records. Built by `fb word library`, never by hand, and published as a zip on alikhver.com
(the only place it is published; page: https://alikhver.com/courthand):

**https://alikhver.com/courthand/CourtHand-Word-Templates.zip**

## What a template is

The court's own Word output (`fb render --engine docx`, the same path `fb word format` takes) for a filing whose
every party's words are a `[placeholder]`, saved as a Word template: the main part's content type is
`wordprocessingml.template.main+xml`, and the document properties name the court, the doc type and the judge (title
and subject), with "CourtHand; court template" as keywords and Gleb Alikhver as author (`dc:creator` and
`cp:lastModifiedBy`, written by `to_dotx` in tools/fb/src/wordlib.rs). Double clicking it in Word opens a new document
from it.

A document made from a template takes its author from the Word user's own name; the template file itself names Gleb
Alikhver as its author (checked in Word on 2026-12-04). Only `fb word template` and `fb word library` write these
properties: a filing formatted with `fb word format` never goes through `to_dotx` and does not carry his name.

So it carries the court's page size, margins, face and size, line spacing and pleading line numbers, the caption, the
signature block and the certificates, and the Word styles (Heading 1 to 3, block quotation, footnotes) the court's
engine sets. A judge's version is rendered on the judge's layout, as `fb build --judge` renders it (docs/JUDGES.md),
with the judge's name in the fields that name the judge.

## How a sample becomes placeholders

`fb word template` starts from the doc type's sample (a fictional one when the folder has one, else the transcribed
one) and keeps its shape, never its words:

- **Frontmatter** (`blank_meta`, tools/fb/src/wordlib.rs): every text value becomes `[Label]`, its label from the key
  (`case_number` gives `[Case number]`, `names` `[Party name]`, a key with `date` `[Date]`), in capitals where the
  sample's text is, with the sample's closing `,` `;` `:` (or `.` after a word) kept. What names the court
  (`court`, `court_lines`, `district`, `division`, `county`, ...) and the party's role (`designation`: `Plaintiff,`)
  stay. What a template reads as a switch stays: true/false, numbers, yes/no, and lower-case tokens (`reply`,
  `district`). A stated count (`word_count`) is 0. `counsel` becomes an attorney block of placeholders. `authorities`
  keeps one entry, the one the body cites. What a court's engine checks for keeps its form: a telephone line keeps
  its digits' shape as zeros (`(000) 000-0000`), an e-mail is `[name]@[firm].com`, and a title keeps "and Demand for
  Jury Trial" (L.R. 38.1 in several districts).
- **Body** (lib/word/blank.lua): headings a filing of the kind always has (INTRODUCTION, ARGUMENT, PRAYER FOR RELIEF,
  COUNT I, FIRST CLAIM FOR RELIEF, ... the list is in the filter, plus any heading the samples of three courts or more
  share, `common_headings`) stay; a paragraph that is only a `{{FIELD}}` the court's filter fills stays; any other heading becomes `[HEADING]` or
  `[Heading]`, once per parent; the text under a heading becomes "[Write this section here.]" (and "[Next
  paragraph.]" where there was more than one); the first list, block quotation and footnote stay as one placeholder
  each, so the court's style for them shows; template markers (`<!-- notice -->`) and fenced divs stay where they are.

## The commands

```sh
fb word template <alias> <doctype> <out.dotx> [--judge <slug>] [--keep-md]
fb word library <out-dir> [--court <alias>]... [--no-judges] [--jobs N] [--keep-going]
```

- `template` makes one. `--keep-md` also writes the placeholder markdown beside it.
- `library` makes all of them into `<out-dir>`: `<Court name> (<alias>)/<Doc type>.dotx`, and
  `<Court name> (<alias>)/Judges/<Judge>/<Doc type>.dotx` for each judge profile with at least one fact, on each doc
  type on the shared document model (a judge with no fact recorded gets the court's template). It writes
  `index.json`, the manifest a later Word add-in can read (court, doc type, judge, file), and `README.txt`.

A judge's version that stops on a `CONFLICT` or an `UNVERIFIED` fact is not made: by design a person reads the order
first (docs/JUDGES.md). It is listed under `judge_needs_review` in `index.json`.

A doc folder listed in `data/word-template-gaps.txt` is a known gap: its engine checks the body for text a
placeholder cannot stand in for (a bankruptcy complaint's consent to final orders, a motion's relief requested) or
fails on its own sample. It is listed under `known_gaps` and does not fail the library. Any other failure is listed
under `failed` and makes `library` exit 1 (`--keep-going` exits 0), and so does a listed gap that builds again, until
its line is removed.

## CI and publishing

`.github/workflows/word-templates.yml`:

- **Pull request** touching `courts/`, `lib/`, `data/`, `fonts/` or `tools/fb/`: the templates of the courts the PR
  touches, plus C.D. Cal. and its judges; a template that fails fails the check; every `.dotx` must be a Word template,
  and the first 25 must open in LibreOffice. Nothing is uploaded.
- **master** (each push that touches those paths, a run by hand, and the run the upstream sync starts after it
  pushes a merge, docs/UPSTREAM-SYNC.md): the whole library, sent to the site repo `GlebSoftware/alikhver.com`. The
  step sets up Node and runs that repo's `scripts/update-courthand-templates.sh <zip> <commit> <this checkout>`,
  which writes data only, all under `public/courthand/`: the templates one file each in `files/`, the library's
  index, and `files/data/*.json` (the site's figures, judge facts and differences, read from the checkout). The site
  turns that data into its pages when it builds, after validating it and scanning every template (no macros, no
  external links, no linked or embedded content); a template that fails the scan is held back on the site, left out
  of its index and zips, and named in this step's log as a warning. The step stages `public/courthand`, force-pushes
  the branch `courthand-templates` and opens a pull request there (or updates the open one). Merging it puts the
  templates on the site; the full zip keeps the link above, which never changes, and is built there at deploy time.
  The step needs the repo secret `SITE_REPO_TOKEN` (a fine-grained token for that one repo, Contents and Pull
  requests read/write, and no Workflows permission); without it the library is built and checked but not sent.

The zip is never published on GitHub: no release, no run artifact (Gleb, 2026-12-03).

To update the site by hand instead: build the library (`fb word library <dir>`), zip the folder, and in the site repo
run `sh scripts/update-courthand-templates.sh <zip> <courthand commit> <courthand checkout>` (Node needed; an older
site script takes only the first two).

Templates are not committed: they are rebuilt from the court folders on every change, so they cannot drift from the
rules or from `fb word format`.

## Limits

- Pagination comes from LibreOffice here; Word may break lines a little differently (docs/DOCX.md).
- The tables of contents and authorities, the word count in a certificate and the page numbers are written when the
  template is made, for the placeholder text: they do not update as the filer types. `fb word format` rebuilds them.
- A pleading-paper template is the court's best-effort Word layout (docs/DOCX.md, "Pleading paper").
- 19 doc folders have no template yet (data/word-template-gaps.txt).

## Later: a Word add-in

The add-in (pick the court and the judge in a side panel) can read `index.json` for its lists and open the matching
`.dotx`, or call `fb word format` for a document already written. Nothing here is specific to the zip.
