//! Multi-pass docx builds (the `reference.docx` + `docx/*.lua` engine of `fb render --engine docx`).
//!
//! A filter that needs page numbers (tables of contents and authorities) cannot know them: it writes needles to
//! `$FORMBOOK_NEEDLES` (format: docxpages.rs) and reads the pages of the previous pass from `$FORMBOOK_PAGES`
//! (`id <TAB> page <TAB> label`; empty on the first pass, when it prints placeholders). A filter that writes neither
//! needles nor `$FORMBOOK_FINAL` gets one plain pandoc pass, as before; one that writes only `$FORMBOOK_FINAL` gets
//! one pass with the footers and last section below. Sections should name those footers: pandoc may renumber the
//! reference document's relationship ids (`rIdFooter1` becomes `rId9`), so a raw sectPr naming one can dangle and
//! the .docx will not open. For a needle-writing filter each pass is:
//!   * pandoc with the reference document and the filters;
//!   * the footers its sections name: `rIdFtrNone` (empty), `rIdFtrPage` (PAGE field) and `rIdFtrAdd`
//!     ("Add-" and the PAGE field), all centered; the document's last sectPr is replaced by the XML the filter
//!     wrote to `$FORMBOOK_FINAL` (pandoc would copy the reference document's); a filter may add footers of its
//!     own (text from the sample, such as a paper's title) in `$FORMBOOK_FOOTERS`, one per line:
//!     `ID <TAB> paragraphs` (the footer's `w:p` elements; the PAGE field is the filter's to write);
//!     a header the same way in `$FORMBOOK_HEADERS` (pleading paper drawn in the header, W.D. Wash.);
//!   * a reproducible archive (docxzip.rs);
//!   * the LibreOffice PDF, and the page of every needle in it.
//!
//! Every pass also gets `$FORMBOOK_META`: the sample's YAML frontmatter as JSON (`pandoc.json.decode`), the values as
//! written, where pandoc's own metadata reads each string as markdown.
//!
//! Every pass also gets `$FORMBOOK_STATE`: a file that is empty before the first pass and is kept across the passes
//! of one render, for a layout decision a pass makes from the pages and every later pass must keep (the Fourth
//! Circuit's sticky headings: a heading a pass left at the foot of a page opens the next page from then on, though
//! it no longer ends a page once moved). The filter reads it, adds what the pages of `$FORMBOOK_PAGES` call for and
//! writes it back; what it adds must depend only on those pages and what is already there, so equal pages give the
//! same document.
//!
//! The passes go on until the pages stop changing (a page list longer than its placeholder can move text).
//! Word may paginate slightly differently from LibreOffice (docs/DOCX.md).
use crate::proc::capture;
use crate::{fail, Res};
use std::path::Path;
use std::process::Command;

const MAX_PASSES: usize = 5;

const FOOTER_NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;
const PAGE_FIELD: &str = r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve"> PAGE </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>1</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r>"#;

fn io(path: &Path, e: std::io::Error) -> crate::Fail {
    fail(2, format!("fb render: {}: {e}", path.display()))
}

fn read(path: &Path) -> Res<String> {
    std::fs::read_to_string(path).map_err(|e| io(path, e))
}

fn write(path: &Path, text: &str) -> Res<()> {
    std::fs::write(path, text).map_err(|e| io(path, e))
}

fn run(cmd: &mut Command, what: &str) -> Res<()> {
    let o = capture(cmd)?;
    if o.status.success() {
        return Ok(());
    }
    eprint!("{}", String::from_utf8_lossy(&o.stderr));
    Err(fail(1, format!("fb render: {what} failed")))
}

/// One pandoc pass: `args` are the reader (`--from=..`), reference document and filter arguments.
fn pandoc(
    court: &Path,
    args: &[String],
    sample: &str,
    pages: &str,
    work: &Path,
    out: &Path,
) -> Res<()> {
    run(
        Command::new("pandoc")
            .current_dir(court)
            .env("FORMBOOK_NEEDLES", work.join("needles.tsv"))
            .env("FORMBOOK_FINAL", work.join("final.xml"))
            .env("FORMBOOK_FOOTERS", work.join("footers.tsv"))
            .env("FORMBOOK_HEADERS", work.join("headers.tsv"))
            .env("FORMBOOK_META", work.join("meta.json"))
            .env("FORMBOOK_STATE", work.join("state.tsv"))
            .env("FORMBOOK_PAGES", pages)
            .args(["--to", "docx"])
            .args(args)
            .arg(sample)
            .arg("-o")
            .arg(out),
        "pandoc",
    )
}

/// The document's last sectPr (just before `</w:body>`) replaced by `last`.
pub(crate) fn replace_final_sect(doc: &str, last: &str) -> Option<String> {
    let body_end = doc.rfind("</w:body>")?;
    let start = doc[..body_end].rfind("<w:sectPr")?;
    let end = doc[start..body_end].rfind("</w:sectPr>")? + start + "</w:sectPr>".len();
    Some(format!("{}{}{}", &doc[..start], last, &doc[end..]))
}

/// The paragraph properties pandoc wrote for the style Xd Note Host, dropped: lib/docx/xdoc.lua hands pandoc a
/// paragraph it wrote as raw XML (its own `<w:pPr>` first) in that style when the paragraph holds a footnote, which
/// only pandoc can write (fb-595.89); pandoc's `<w:pPr>` before it would be a second one.
pub(crate) fn drop_note_host(doc: &str) -> String {
    doc.replace(r#"<w:pPr><w:pStyle w:val="XdNoteHost" /></w:pPr>"#, "")
        .replace(r#"<w:pPr><w:pStyle w:val="XdNoteHost"/></w:pPr>"#, "")
}

/// drop_note_host in a .docx that `finish` does not rewrite (a filter without sections of its own), in place.
fn drop_note_host_in(docx: &Path, work: &Path) -> Res<()> {
    let x = work.join("parts-host");
    crate::docxzip::unpack(docx, &x)?;
    let dp = x.join("word/document.xml");
    let doc = read(&dp)?;
    let tidy = drop_note_host(&doc);
    if tidy == doc {
        return Ok(());
    }
    write(&dp, &tidy)?;
    crate::docxzip::pack(&x, docx)
}

/// The footers a filter wrote to `$FORMBOOK_FOOTERS` (`prefix` "ftr"), or the headers it wrote to `$FORMBOOK_HEADERS`
/// ("hdr"): one per line, `ID <TAB> paragraphs` (the `w:p` elements of the part), as `(id, file, paragraphs)`; the
/// file names follow the line order.
fn filter_parts(text: &str, prefix: &str) -> Vec<(String, String, String)> {
    text.lines()
        .filter_map(|l| l.split_once('\t'))
        .enumerate()
        .map(|(n, (id, paras))| {
            (
                id.to_string(),
                format!("{prefix}-own{}.xml", n + 1),
                paras.to_string(),
            )
        })
        .collect()
}

/// Footers, the last section and a reproducible archive, in place.
fn finish(docx: &Path, work: &Path) -> Res<()> {
    let x = work.join("parts");
    crate::docxzip::unpack(docx, &x)?;
    let centered = |runs: &str| {
        format!(
            r#"<w:p><w:pPr><w:spacing w:before="0" w:after="0"/><w:jc w:val="center"/></w:pPr>{runs}</w:p>"#
        )
    };
    let mut footers = vec![
        ("rIdFtrNone".into(), "ftr-none.xml".into(), centered("")),
        (
            "rIdFtrPage".into(),
            "ftr-page.xml".into(),
            centered(PAGE_FIELD),
        ),
        (
            "rIdFtrAdd".into(),
            "ftr-add.xml".into(),
            centered(&format!("<w:r><w:t>Add-</w:t></w:r>{PAGE_FIELD}")),
        ),
    ];
    let own = work.join("footers.tsv");
    if own.is_file() {
        footers.extend(filter_parts(&read(&own)?, "ftr"));
    }
    let mut parts: Vec<_> = footers
        .into_iter()
        .map(|f| (("ftr", "footer"), f))
        .collect();
    let own = work.join("headers.tsv");
    if own.is_file() {
        parts.extend(
            filter_parts(&read(&own)?, "hdr")
                .into_iter()
                .map(|h| (("hdr", "header"), h)),
        );
    }
    let mut rels = String::new();
    let mut types = String::new();
    for ((tag, kind), (id, file, paras)) in &parts {
        write(
            &x.join("word").join(file),
            &format!(
                r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:{tag} {FOOTER_NS}>{paras}</w:{tag}>"#
            ),
        )?;
        rels.push_str(&format!(r#"<Relationship Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/{kind}" Id="{id}" Target="{file}"/>"#));
        types.push_str(&format!(r#"<Override PartName="/word/{file}" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.{kind}+xml"/>"#));
    }
    let rp = x.join("word/_rels/document.xml.rels");
    write(
        &rp,
        &read(&rp)?.replacen("</Relationships>", &format!("{rels}</Relationships>"), 1),
    )?;
    let tp = x.join("[Content_Types].xml");
    write(
        &tp,
        &read(&tp)?.replacen("</Types>", &format!("{types}</Types>"), 1),
    )?;
    let dp = x.join("word/document.xml");
    let last = read(&work.join("final.xml"))?;
    let doc = replace_final_sect(&drop_note_host(&read(&dp)?), last.trim())
        .ok_or_else(|| fail(1, "fb render: the document has no final sectPr"))?;
    write(&dp, &doc)?;
    crate::docxzip::pack(&x, docx)
}

/// The sample's YAML frontmatter as JSON, for `$FORMBOOK_META`: the values as written (pandoc's metadata reads
/// every string as markdown); `{}` for a sample without one.
pub(crate) fn write_meta(sample: &Path, work: &Path) -> Res<()> {
    let text = read(sample)?;
    let json = match crate::lint::metadata::frontmatter(&text) {
        Err(_) => "{}".to_string(),
        Ok(yaml) => {
            let v: serde_yaml::Value = serde_yaml::from_str(yaml).map_err(|e| {
                fail(
                    1,
                    format!("fb render: {}: frontmatter: {e}", sample.display()),
                )
            })?;
            serde_json::to_string(&v).map_err(|e| {
                fail(
                    1,
                    format!("fb render: {}: frontmatter: {e}", sample.display()),
                )
            })?
        }
    };
    write(&work.join("meta.json"), &json)
}

/// The LibreOffice export filter that writes Word bookmarks as named destinations (the destination needles).
const PDF_DESTS: &str = r#"pdf:writer_pdf_Export:{"ExportBookmarksToPDFDestination":{"type":"boolean","value":"true"}}"#;

/// The pages file of the LibreOffice PDF of `docx`.
fn pages_of(docx: &Path, n: usize, work: &Path) -> Res<String> {
    let pdf = work.join(format!("pages{n}.pdf"));
    let needles = read(&work.join("needles.tsv"))?;
    // the bookmarks as named destinations when a needle asks for one (docxpages.rs); the layout is the same
    let filter = if crate::docxpages::wants_dests(&needles) {
        PDF_DESTS
    } else {
        "pdf"
    };
    crate::engines::convert_with(docx, &pdf, work, filter)?;
    let o = capture(Command::new("pdftotext").arg(&pdf).arg("-"))?;
    if !o.status.success() {
        return Err(fail(1, "fb render: pdftotext failed"));
    }
    let pages = crate::docxpages::page_texts(&String::from_utf8_lossy(&o.stdout));
    // the lines' places, for the position needles of fills (docxpages.rs)
    let lines = if crate::docxpages::wants_lines(&needles) {
        let o = capture(
            Command::new("pdftotext")
                .arg("-bbox-layout")
                .arg(&pdf)
                .arg("-"),
        )?;
        if !o.status.success() {
            return Err(fail(1, "fb render: pdftotext -bbox-layout failed"));
        }
        crate::docxpages::bbox_lines(&String::from_utf8_lossy(&o.stdout))
    } else {
        vec![]
    };
    let word = crate::engines::pdf_backend() == crate::engines::PdfBackend::Word;
    let dests = if crate::docxpages::wants_dests(&needles) && word {
        // Word's own layout of the bookmarks, written beside the PDF by tools/word/word-pdf.ps1
        crate::docxpages::word_dests(&read(&crate::engines::word_dests_path(&pdf))?)
    } else if crate::docxpages::wants_dests(&needles) {
        let o = capture(Command::new("pdfinfo").arg("-dests").arg(&pdf))?;
        let info = capture(Command::new("pdfinfo").arg(&pdf))?;
        let height = String::from_utf8_lossy(&info.stdout)
            .lines()
            .find_map(|l| l.strip_prefix("Page size:"))
            .and_then(|s| s.split_whitespace().nth(2))
            .and_then(|h| h.parse().ok())
            .unwrap_or(792.0);
        let raw = std::fs::read(&pdf).map_err(|e| io(&pdf, e))?;
        crate::docxpages::dests(&String::from_utf8_lossy(&o.stdout), &raw, height)
    } else {
        Default::default()
    };
    lookup_or_raw(&needles, &pages, &lines, &dests, || {
        let o = capture(Command::new("pdftotext").arg("-raw").arg(&pdf).arg("-"))?;
        if !o.status.success() {
            return Err(fail(1, "fb render: pdftotext -raw failed"));
        }
        Ok(crate::docxpages::raw_page_texts(&String::from_utf8_lossy(
            &o.stdout,
        )))
    })
}

/// The needles' pages from the text in pdftotext's reading order, or, when a needle is not found there, from the text
/// in the PDF's content order (`raw`, `pdftotext -raw`: LibreOffice writes it in the document's order), used only
/// when it finds every needle (fb-595.96). The reading order can set a line's text after the paragraphs below it: a
/// heading's title at the tab after its label, in a column no other line starts at (the C.D. Cal. memorandum's
/// "A." headings half an inch in, on 24 pt lines), so its needle is in neither order of the words there. A lookup that
/// succeeds in the reading order is the one it always was.
pub(crate) fn lookup_or_raw(
    needles: &str,
    pages: &[String],
    lines: &[crate::docxpages::PageLines],
    dests: &std::collections::HashMap<String, (usize, f64)>,
    raw: impl FnOnce() -> Res<Vec<String>>,
) -> Res<String> {
    match crate::docxpages::lookup_all(needles, pages, lines, dests) {
        Ok(found) => Ok(found),
        Err(e) => {
            let raw = raw()?;
            if raw.len() != pages.len() {
                return Err(fail(1, e));
            }
            crate::docxpages::lookup_all(needles, &raw, lines, dests).map_err(|_| fail(1, e))
        }
    }
}

/// Build `sample` into `out` (a .docx): one pass for a filter without needles, otherwise passes until the pages
/// settle. `args` are the `--from`, `--reference-doc` and `--lua-filter` arguments; `work` is scratch space.
pub fn render(court: &Path, args: &[String], sample: &str, out: &Path, work: &Path) -> Res<()> {
    write_meta(&court.join(sample), work)?;
    write(&work.join("state.tsv"), "")?;
    let pass = |n: usize| work.join(format!("pass{n}.docx"));
    pandoc(court, args, sample, "", work, &pass(1))?;
    if !work.join("needles.tsv").is_file() {
        if work.join("final.xml").is_file() {
            finish(&pass(1), work)?;
        } else {
            drop_note_host_in(&pass(1), work)?;
        }
        return crate::proc::move_file(&pass(1), out).map_err(|e| io(out, e));
    }
    finish(&pass(1), work)?;
    let mut prev = pages_of(&pass(1), 1, work)?;
    for n in 2..=MAX_PASSES {
        let pf = work.join(format!("pages{}.tsv", n - 1));
        write(&pf, &prev)?;
        pandoc(court, args, sample, &pf.to_string_lossy(), work, &pass(n))?;
        finish(&pass(n), work)?;
        let cur = pages_of(&pass(n), n, work)?;
        if cur == prev {
            return std::fs::copy(pass(n), out)
                .map(|_| ())
                .map_err(|e| io(out, e));
        }
        prev = cur;
    }
    Err(fail(
        1,
        format!("fb render: the pages did not settle in {MAX_PASSES} passes"),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_needle_missing_in_the_reading_order_is_looked_up_in_the_content_order() {
        // (fb-595.96) a heading's title read after the paragraph below it: not in the reading order, found in the raw one
        let needles =
            "h1\tB\taplaintiffsallegedlysnapshotdefendantis\taplaintiffsallegedlysnapshot\n";
        let flow = vec![
            "intro".to_string(),
            "adefendantisplaintiffsallegedlysnapshot".to_string(),
        ];
        let raw = vec![
            "intro".to_string(),
            "aplaintiffsallegedlysnapshotdefendantis".to_string(),
        ];
        let none = std::collections::HashMap::new();
        let got = lookup_or_raw(needles, &flow, &[], &none, || Ok(raw.clone())).unwrap();
        assert_eq!(got, "h1\t2\t-\n");
        // found in the reading order: the raw text is not read at all
        let got = lookup_or_raw(needles, &raw, &[], &none, || panic!("read the raw text")).unwrap();
        assert_eq!(got, "h1\t2\t-\n");
        // in neither: the reading order's error
        assert!(lookup_or_raw(needles, &flow, &[], &none, || Ok(flow.clone())).is_err());
    }

    #[test]
    fn a_justified_paragraph_read_as_columns_is_found_in_the_content_order_over_a_page_end() {
        // (fb-tfj22) a justified paragraph's lines with the same wide spaces: pdftotext's reading order reads them as
        // two columns (q, s before p, r); its content order holds them in order, the page's footer ("Add-3") first
        let flow = crate::docxpages::page_texts(
            "Statute 5\nRegulations\nqqqq05\nssss05\n\npppp05\nrrrr05\n\nAdd-3\n\u{c}\
             tttt05 end.\nStatute 6\nThe text.\n\nAdd-4\n\u{c}",
        );
        let raw = "Add-3\nStatute 5\nRegulations pppp05\nqqqq05 rrrr05\nssss05\n\u{c}\
                   Add-4\ntttt05 end.\nStatute 6\nThe text.\n\u{c}";
        let needles = "A:1\tB\tstatute5regulations\tstatute5\n\
            p1\tB\tregulationspppp05qqqq05rrrr05ssss05tttt05end\tregulationspppp05qqqq05rrrr05ssss05tttt05end\n\
            A:2\tB\tstatute6thetext\tstatute6\n";
        let none = std::collections::HashMap::new();
        let got = lookup_or_raw(needles, &flow, &[], &none, || {
            Ok(crate::docxpages::raw_page_texts(raw))
        })
        .unwrap();
        assert_eq!(got, "A:1\t1\t-\np1\t1\t-\nA:2\t2\t-\n");
        // the raw text read as the reading order's (its footer kept): the needle over the page end is not found
        let err = lookup_or_raw(needles, &flow, &[], &none, || {
            Ok(crate::docxpages::page_texts(raw))
        })
        .unwrap_err();
        assert!(format!("{err:?}").contains("p1"), "{err:?}");
    }

    #[test]
    fn replaces_only_the_last_sectpr() {
        let doc = r#"<w:body><w:p><w:pPr><w:sectPr><a/></w:sectPr></w:pPr></w:p><w:sectPr w:x="1"><b/></w:sectPr></w:body>"#;
        let got = replace_final_sect(doc, "<w:sectPr><c/></w:sectPr>").unwrap();
        assert_eq!(
            got,
            r#"<w:body><w:p><w:pPr><w:sectPr><a/></w:sectPr></w:pPr></w:p><w:sectPr><c/></w:sectPr></w:body>"#
        );
        assert!(replace_final_sect("<w:body></w:body>", "x").is_none());
    }

    #[test]
    fn drops_the_note_host_s_paragraph_properties() {
        let doc = r#"<w:p><w:pPr><w:pStyle w:val="XdNoteHost" /></w:pPr><w:pPr><w:jc w:val="center"/></w:pPr><w:r><w:t>A</w:t></w:r></w:p><w:p><w:pPr><w:pStyle w:val="BodyText" /></w:pPr></w:p>"#;
        assert_eq!(
            drop_note_host(doc),
            r#"<w:p><w:pPr><w:jc w:val="center"/></w:pPr><w:r><w:t>A</w:t></w:r></w:p><w:p><w:pPr><w:pStyle w:val="BodyText" /></w:pPr></w:p>"#
        );
    }

    #[test]
    fn reads_the_filter_footers() {
        let got = filter_parts("rIdA\t<w:p/>\nbad line\nrIdB\t<w:p><w:r/></w:p>\n", "ftr");
        assert_eq!(filter_parts("rIdH\t<w:p/>\n", "hdr")[0].1, "hdr-own1.xml");
        assert_eq!(
            got,
            [
                (
                    "rIdA".to_string(),
                    "ftr-own1.xml".to_string(),
                    "<w:p/>".to_string()
                ),
                (
                    "rIdB".to_string(),
                    "ftr-own2.xml".to_string(),
                    "<w:p><w:r/></w:p>".to_string()
                )
            ]
        );
    }
}
