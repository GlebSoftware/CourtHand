<p align="center"><img src="brand/courthand-readme.svg" alt="CourtHand. Filings formatted to the court's rules and the judge's own." width="720"></p>

# CourtHand

**Judge-aware court filing templates.** Write your brief in plain text. CourtHand turns it into a filing that follows
the court's rules **and** the assigned judge's own standing order, as a PDF or a Word file.

You do not need to know how to code. You use it by asking an AI assistant in plain English (see
[How to use it](#how-to-use-it)).

## What it does

CourtHand does two jobs.

**1. It formats your filing to the court's rules.** CourtHand has ready-made templates for about 1,200
kinds of filings across 376 courts. That covers every federal court (district, bankruptcy, appeals and the U.S.
Supreme Court) and most state courts. Each template was written from the court's own published rules. It was then
checked against a real brief that someone actually filed in that court.

A template handles the parts that are easy to get wrong:
- the caption or cover page
- margins, fonts and line spacing
- page and word limits
- tables of contents and of authorities
- the certificates and signature block

**2. It applies the judge's own rules on top.** A court's local rules are only part of it. Many judges add
formatting rules of their own in a standing order, and a brief that follows the local rules can still break them. Two
real examples, both from the Central District of California:

- Judge Fernando L. Aenlle-Rocha limits replies to 4,200 words. The court's own rule allows 7,000.
- Judge Otis D. Wright II requires 12-point footnotes. The court's standard format uses 14 point.

When you name the judge, CourtHand looks up that judge's requirements and applies them. It also prints each
requirement next to the exact sentence of the order it comes from, with a link, so you can check it yourself.

## Word templates

Just want a Word file? **[Download the Word template library](https://github.com/GlebSoftware/courthand/releases/download/word-templates/CourtHand-Word-Templates.zip)**
(a zip of .dotx templates). Unzip it, open your court's folder and double-click a template. Word opens a new document
already set to the court's rules. Replace every [bracketed] placeholder with your own text. Judges with formatting
rules of their own have their own versions, in the court's Judges folder. Check the court's current rules and the
judge's order before you file.

## How to use it

You need an AI assistant that can run programs on your computer. Claude Code, the Claude desktop app (in its code or
Cowork mode), Codex and Cursor all work. A chat-only assistant that can only talk cannot do this. It runs on a Mac
or on Linux. On Windows, use it through WSL (the Windows Subsystem for Linux).

**Step 1. Set it up once.** Copy the text below and paste it to your assistant. It installs everything and tells you
what it did. It asks before it installs anything.

<details>
<summary>Setup text to paste to your assistant</summary>

```text
Set up CourtHand, the judge-aware court filing templates, from https://github.com/GlebSoftware/courthand for me.

1. Clone https://github.com/GlebSoftware/courthand into ~/courthand and work in that folder.
2. Read skills/formbook/SKILL.md and docs/JUDGES.md before you do anything else.
3. Check that git, curl, perl, a C compiler (Ubuntu or WSL: the build-essential package; macOS: the
   Xcode Command Line Tools) and Rust's cargo are installed. Ask me before you install anything that is
   missing; install Rust with rustup (https://rustup.rs).
4. Run `bash tools/bootstrap.sh` from the repository folder. Use bash, not sh: on Ubuntu, sh is a
   different shell and the script fails there. It installs the typesetting tools into
   ~/.local/share/formbook without administrator rights and can take a while. If the only tools it
   reports MISSING are `bend` and `br`, that is fine: those are for template contributors.
5. Put the tools on the PATH in every shell you use for this: the line the bootstrap prints, or
   export PATH="$HOME/.local/share/formbook/env/bin:$(echo "$HOME"/.local/share/formbook/texlive/bin/*):$PATH"
6. If I want Word files, check `soffice --version` (LibreOffice). If it is missing, ask me before you
   install it.
7. Some court templates use the exact Times New Roman files pinned in data/render-pin.json. If a build
   stops and asks for them, tell me and ask before you install them (Ubuntu or WSL: the
   ttf-mscorefonts-installer package; on a Mac the system copy is a different version and must not be
   used: follow the error message). Until then, build with --engine latex (PDF) or --engine docx (Word).
8. Confirm it works: run `just judges list cacd` and show me the first few lines.

Then tell me what you installed and anything that did not work.
```

</details>

**Step 2. Ask for a filing in your own words.** For example:

- "Here is my reply brief. Format it for Judge Aenlle-Rocha in the Central District of California, as a PDF."
- "I am opposing a motion before Judge Wright in C.D. Cal. What does his standing order require? I'd like the brief
  as a Word file."
- "Which judges in the Eastern District of Pennsylvania have formatting requirements of their own?"
- "Format this complaint for the Southern District of Texas." (Without a judge, it uses the court's rules.)

With each filing you get a list of every judge requirement it applied. You also get a short checklist of things it
cannot do for you, such as hearing days, proposed orders and courtesy copies.

## Which judges are covered today

The court templates cover the courts listed above. The judge layer is newer. Today it covers motion briefs (a
motion's memorandum, an opposition or a reply) in 11 federal district courts:
- Central and Northern California
- Middle and Southern Florida
- Northern Georgia
- Northern Illinois
- New Jersey
- Southern New York
- Eastern Pennsylvania
- Northern and Southern Texas

Those courts have 453 judges on file. 92 of them have formatting requirements recorded so far. For a judge with
nothing recorded, you get the court's standard format. That does not mean the judge has no requirements, only that
none have been collected yet. Always read the judge's current order.

## Help wanted: judges' requirements

Judges' requirements are collected from each court's own published standing orders. The index used to find them,
[LawSnap's judge pages](https://lawsnap.com/courts/), lists only federal judges and California and Florida state
judges. Every other state's judges, and many federal judges, have nothing on file yet.

**If you know a judge's specific requirements, please email me at
[gleb@alikhver.com](mailto:gleb@alikhver.com) so I can add them, or
[open an issue](https://github.com/GlebSoftware/courthand/issues/new).** Examples are a word limit, a font size, a
rule about footnotes, or a required certificate. A link to the judge's standing order or procedures page is ideal.
Telling me which court and judge it is helps too.

## What it will not do

- **It is not legal advice.** You are responsible for checking the judge's current order and the court's current rules
  before you file.
- **It stops rather than guesses.** It stops and tells you why when:
  - a requirement can't be confirmed in the court's own copy of the order
  - a judge's rule clashes with the court's template
- **Page limits are reported, not enforced.** Word limits are enforced where the court's template counts words. Today
  that is the Central District of California and the Southern District of New York.
- **Word files are best effort.** Some layouts do not come out exactly right in Word, especially numbered pleading
  paper. The PDF is the reference version.

## Credits and license

CourtHand is free and open source under the GNU General Public License v3
([LICENSE](https://github.com/GlebSoftware/courthand/blob/master/LICENSE)). The court templates and tools come from
[formbook](https://github.com/davidawad/formbook) by David Awad and its contributors, and they stay up to date with it
automatically. CourtHand's judge layer is © 2026 Gleb Alikhver | Alikhver.com
([NOTICE](https://github.com/GlebSoftware/courthand/blob/master/NOTICE.md)).

The name comes from court hand, the formal script that English courts kept their records in until the 1730s.
The logo files are in [brand/](brand/).

For developers: the technical documentation, the full court index and contributor instructions are in the
[repository's main README](https://github.com/GlebSoftware/courthand/blob/master/README.md#formbook).
