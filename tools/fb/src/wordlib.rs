//! `fb word template` and `fb word library`: Word templates (.dotx) made by the same renderer as `fb word format`
//! (docs/WORD-TEMPLATES.md).
//!
//!   fb word template <alias> <doctype> <out.dotx> [--judge <slug>] [--keep-md]
//!       One template: the doc type's sample with every party's words replaced by [placeholders] (`blank`, and
//!       lib/word/blank.lua for the body), rendered by the doc type's docx engine (with `--judge`, on the judge's
//!       layout, as `fb build --judge` does) and saved as a Word template.
//!   fb word library <out-dir> [--court <alias>]... [--no-judges] [--jobs N] [--keep-going]
//!       Every template: one per doc type with a Word engine, one per judge profile and doc type on the shared
//!       document model, a manifest (`index.json`) and a README.
//!
//! A template is never written by hand: it is the court's own docx output for a filing of placeholders, so a change
//! to a court's rules or Word engine reaches the template the next time the library is built.
use crate::proc::TempDir;
use crate::word::{
    absolute, markdown, pandoc, read, reader_of, split_markdown, write, writer_for, Staged,
};
use crate::{fail, repo_root, Res};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

pub const COPYRIGHT: &str = "Gleb Alikhver | Alikhver.com";

/// The author a template's document properties name (`dc:creator`, `cp:lastModifiedBy`). Only `to_dotx` writes it,
/// so only `fb word template` and `fb word library` carry it; `fb word format` never calls `to_dotx`, and a document
/// a person makes from a template takes its author from that person's Word.
pub const TEMPLATE_AUTHOR: &str = "Gleb Alikhver";

const TEMPLATE_CT: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.template.main+xml";
const DOCUMENT_CT: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml";

// ---------------------------------------------------------------- the frontmatter of placeholders

/// Keys whose values name the court, not a party (kept as the sample has them).
const COURT_KEYS: &[&str] = &[
    "court",
    "court_lines",
    "court_line",
    "court_name",
    "district",
    "division",
    "county",
    "judicial_district",
    "designation",
    "word_processor",
    "toc",
    "tables",
    "filing_type",
    "transcription",
    "kind",
    "paper",
];

/// Keys that hold a judge's name.
fn is_judge_key(k: &str) -> bool {
    k == "judge" || k.ends_with("_judge") || k == "presiding_judge" || k == "judge_name"
}

/// Keys that hold a count the filer states (a word count): 0 in a template.
fn is_count_key(k: &str) -> bool {
    k.contains("count") || k == "words" || k == "pages"
}

/// A lower-case token (`reply`, `district`, `r12b6`) or a yes/no in any case: a switch a template reads, kept.
fn is_switch(s: &str) -> bool {
    if matches!(
        s.to_ascii_lowercase().as_str(),
        "yes" | "no" | "y" | "n" | "true" | "false" | "x" | "none" | "n/a"
    ) {
        return true;
    }
    // a case number ("26-cv-8973") is not a switch: a switch starts with a letter and has few digits, or is a short
    // number ("11", a bankruptcy chapter)
    let digits = s.chars().filter(char::is_ascii_digit).count();
    if digits == s.len() {
        return digits <= 3;
    }
    s.chars().next().is_some_and(|f| f.is_ascii_lowercase())
        && digits <= 3
        && s.chars().all(|c| {
            c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '_' | '-' | '.' | '/')
        })
}

/// The words a placeholder of key `k` says.
fn label(k: &str) -> String {
    let named = match k {
        "names" | "name" | "parties" | "party" => "Party name",
        "case_number" | "docket" | "cause_number" | "case_no" | "number" => "Case number",
        "signer" | "attorney" | "attorney_name" => "Attorney name",
        "firm" => "Law firm",
        "cite" | "citation" => "citation",
        "email" => "Email",
        "phone" | "telephone" => "Telephone",
        "address" => "Address",
        "lines" => "Signature line",
        "bar_number" | "bar" | "sbn" => "Bar number",
        _ if k.contains("date") || k == "dated" => "Date",
        _ => "",
    };
    if !named.is_empty() {
        return named.to_string();
    }
    let words = k.replace(['_', '-'], " ");
    let mut c = words.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => "Text".to_string(),
    }
}

/// The text ends a sentence with a word of four letters or more (`Defendant.`), not an abbreviation (`a.m.`, `Jr.`).
fn ends_with_word(s: &str) -> bool {
    s.split_whitespace().last().is_some_and(|w| {
        w.chars().filter(|c| c.is_alphabetic()).count() >= 4
            && !w.trim_end_matches('.').contains('.')
    })
}

/// `[Label]`, upper case where the sample's text is, with the sample's closing `,` `;` `.` or `:` after it.
fn placeholder(k: &str, sample: &str) -> String {
    let l = label(k);
    let letters: Vec<char> = sample.chars().filter(|c| c.is_alphabetic()).collect();
    let upper = letters.len() > 3 && letters.iter().all(|c| !c.is_lowercase());
    let l = if upper { l.to_uppercase() } else { l };
    let tail: String = sample
        .trim_end()
        .chars()
        .last()
        .filter(|c| matches!(c, ',' | ';' | ':') || (*c == '.' && ends_with_word(sample)))
        .map(String::from)
        .unwrap_or_default();
    // "[Label]:" would be a markdown link reference definition: the colon goes inside
    if tail == ":" {
        return format!("[{l}:]");
    }
    format!("[{l}]{tail}")
}

/// Phrases a court's rules ask a value to carry (L.R. 38.1: a jury demand in the title): kept after the placeholder,
/// in the sample's own words.
const KEPT_PHRASES: &[&str] = &[
    "and demand for jury trial",
    "demand for jury trial",
    "jury trial demanded",
];

fn with_kept_phrase(placeholder: String, sample: &str) -> String {
    let low = sample.to_lowercase();
    for p in KEPT_PHRASES {
        if let Some(i) = low.find(p) {
            if let Some(orig) = sample.get(i..i + p.len()) {
                let (head, tail) = placeholder
                    .split_at(placeholder.rfind(']').map_or(placeholder.len(), |e| e + 1));
                return format!("{head} {orig}{tail}");
            }
        }
    }
    placeholder
}

/// A telephone or fax line (`Telephone: (334) 241-8000`): ten digits or more and few letters. A court's engine may
/// check that the signature block has one (Fed. R. Civ. P. 11(a)), so it keeps its form with every digit a 0.
fn is_phone(s: &str) -> bool {
    const WORDS: &[&str] = &[
        "telephone", "phone", "tel", "fax", "facsimile", "ph", "t", "f", "p", "c", "m", "cell", "mobile", "direct",
        "office", "main", "ext", "x",
    ];
    // only digits and the words that name the line: a name or an address with digits is not a telephone line
    let words_ok = s
        .split(|c: char| !c.is_alphabetic())
        .filter(|w| !w.is_empty())
        .all(|w| WORDS.contains(&w.to_lowercase().as_str()));
    s.chars().filter(char::is_ascii_digit).count() >= 10 && words_ok && !s.contains('@')
}

fn zero_digits(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_ascii_digit() { '0' } else { c })
        .collect()
}

/// A counsel block of placeholders, as long as the sample's.
fn counsel_block(n: usize) -> Vec<Value> {
    let lines = [
        "[Attorney name] ([Bar number])",
        "[Law firm]",
        "[Street address]",
        "[City, State ZIP]",
        "Telephone: [Telephone]",
        "Email: [Email]",
        "",
        "Attorneys for [Party name]",
    ];
    lines
        .iter()
        .take(n.clamp(1, lines.len()))
        .map(|s| Value::String(s.to_string()))
        .collect()
}

/// The sample's frontmatter with every party's words replaced by placeholders: what names the court and what a
/// template reads as a switch (true/false, numbers, lower-case tokens) stay; `authorities` keeps one entry, `toa`.
/// `judge` (a display name) fills the fields that name the judge.
pub fn blank_meta(meta: &Value, judge: Option<&str>, toa: Option<&str>) -> Value {
    fn walk(key: &str, v: &Value, judge: Option<&str>) -> Value {
        // what names the court is text or lines of text; a list of records under such a key (a "designation" of
        // record documents) is the case's own
        let plain = match v {
            Value::String(s) => s.len() <= 80,
            Value::Array(a) => a.iter().all(|x| x.as_str().is_some_and(|s| s.len() <= 80)),
            _ => false,
        };
        // a role ("Plaintiff,", "Defendants-Appellees.") is a word or two; "Counsel for Defendant, Acme Inc." is not
        let role_ok = key != "designation" || v.as_str().is_some_and(|s| s.split_whitespace().count() <= 3);
        if COURT_KEYS.contains(&key) && plain && role_ok {
            return v.clone();
        }
        match v {
            Value::Bool(_) | Value::Null => v.clone(),
            Value::Number(_) if is_count_key(key) => json!(0),
            Value::Number(_) => v.clone(),
            Value::String(s) if s.trim().is_empty() || is_switch(s.trim()) => v.clone(),
            Value::String(s) if is_judge_key(key) => Value::String(match judge {
                Some(n) => format!("Hon. {n}"),
                None => placeholder("judge", s),
            }),
            Value::String(s) if is_phone(s) && label(key) != "Case number" => {
                Value::String(zero_digits(s))
            }
            Value::String(s) if s.contains('@') && !s.contains(' ') => json!("[name]@[firm].com"),
            Value::String(s) if s.contains('@') => json!("Email: [name]@[firm].com"),
            Value::String(s) => Value::String(with_kept_phrase(placeholder(key, s), s)),
            Value::Array(a) if a.is_empty() => v.clone(),
            Value::Array(a) if a.iter().all(Value::is_string) => {
                if key == "counsel" || key.starts_with("counsel_") && key.ends_with("lines") {
                    return Value::Array(counsel_block(a.len()));
                }
                Value::Array(a.iter().map(|x| walk(key, x, judge)).collect())
            }
            Value::Array(a) => Value::Array(a.iter().map(|x| walk(key, x, judge)).collect()),
            Value::Object(m) => Value::Object(
                m.iter()
                    .map(|(k, x)| (k.clone(), walk(k, x, judge)))
                    .collect(),
            ),
        }
    }
    let mut out = Map::new();
    for (k, v) in meta.as_object().into_iter().flatten() {
        if k == "authorities" {
            let one: Map<String, Value> = v
                .as_object()
                .into_iter()
                .flatten()
                .filter(|(key, _)| Some(key.as_str()) == toa)
                .map(|(key, entry)| {
                    let mut e = walk(key, entry, judge);
                    if let Some(o) = e.as_object_mut() {
                        if o.contains_key("name") {
                            o.insert("name".into(), json!("[Case name]"));
                        }
                    }
                    (key.clone(), e)
                })
                .collect();
            out.insert(k.clone(), Value::Object(one));
            continue;
        }
        out.insert(k.clone(), walk(k, v, judge));
    }
    Value::Object(out)
}

/// The authority a template cites: the first case of `authorities`, else the first entry (when the body cites one).
fn toa_key(meta: &Value, body: &str) -> Option<String> {
    if !body.contains("](toa:") {
        return None;
    }
    let m = meta.get("authorities")?.as_object()?;
    m.iter()
        .find(|(_, e)| e.get("kind").and_then(Value::as_str) == Some("case"))
        .or_else(|| m.iter().next())
        .map(|(k, _)| k.clone())
}

// ---------------------------------------------------------------- one template

/// The samples of doc type `dt` in `folder` (a court root holds several doc types; a doc-type folder one).
fn samples_of(folder: &Path, dt: &str) -> Vec<PathBuf> {
    let all = crate::filing::inputs(folder);
    let last = dt.rsplit('/').next().unwrap_or(dt);
    let mine: Vec<PathBuf> = all
        .iter()
        .filter(|p| {
            let n = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            crate::layout::id_of(crate::layout::INPUT, &n)
                .and_then(crate::layout::split_id)
                .is_some_and(|(d, _)| d == last)
        })
        .cloned()
        .collect();
    if mine.is_empty() {
        all
    } else {
        mine
    }
}

/// The sample a template is made from: a fictional one (no FILED-EXAMPLE of the same id) when there is one.
fn template_sample(folder: &Path, dt: &str) -> Option<PathBuf> {
    let all = samples_of(folder, dt);
    all.iter()
        .find(|p| {
            let n = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let id = n.trim_start_matches("INPUT-").trim_end_matches(".md");
            !folder
                .join("usage")
                .join(format!("FILED-EXAMPLE-{id}.pdf"))
                .is_file()
        })
        .or(all.first())
        .cloned()
}

/// Headings that the samples of three courts or more share (a section a kind of filing has, such as "IDENTITY OF
/// PARTIES AND COUNSEL"), one a line: lib/word/blank.lua keeps them as they are. A heading only one sample has is
/// taken to be that case's own.
pub fn common_headings(root: &Path) -> String {
    fn key(line: &str) -> Option<String> {
        let t = line.trim_start_matches('#');
        if t.len() == line.len() || !t.starts_with(' ') {
            return None;
        }
        let t = t.split(" {").next().unwrap_or(t).trim();
        (!t.is_empty()).then(|| t.to_string())
    }
    fn folders(d: &Path, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                if p.file_name().is_some_and(|n| n == "usage") {
                    out.push(p.clone());
                } else {
                    folders(&p, out);
                }
            }
        }
    }
    let mut usage = vec![];
    folders(&root.join("courts"), &mut usage);
    // heading (upper case) -> the courts whose samples have it, and its first spelling
    let mut seen: std::collections::BTreeMap<
        String,
        (std::collections::BTreeSet<PathBuf>, String),
    > = Default::default();
    for u in usage {
        let court = u
            .ancestors()
            .find(|a| a.join("court.json").is_file())
            .map_or_else(|| u.clone(), Path::to_path_buf);
        for e in std::fs::read_dir(&u).into_iter().flatten().flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if !(n.starts_with("INPUT-") && n.ends_with(".md")) {
                continue;
            }
            let text = std::fs::read_to_string(e.path()).unwrap_or_default();
            let (_, body) = split_markdown(&text);
            for h in body.lines().filter_map(key) {
                let e = seen
                    .entry(h.to_uppercase())
                    .or_insert_with(|| (Default::default(), h));
                e.0.insert(court.clone());
            }
        }
    }
    // three courts: a heading of one case transcribed for two doc types (or an appeal) stays out
    seen.into_values()
        .filter(|(courts, _)| courts.len() >= 3)
        .map(|(_, h)| format!("{h}\n"))
        .collect()
}

/// The writer `writer_for` gives, with raw HTML back on: a template marker (`<!-- notice -->`) is an HTML comment.
fn with_markers(writer: &str) -> String {
    if writer.starts_with("markdown")
        || writer.starts_with("commonmark")
        || writer.starts_with("gfm")
    {
        format!("{writer}+raw_html")
    } else {
        writer.to_string()
    }
}

/// The markdown of a template: the sample's shape, with placeholders for every party's words.
pub fn blank_markdown(root: &Path, folder: &Path, dt: &str, judge: Option<&str>) -> Res<String> {
    let sample = template_sample(folder, dt).ok_or_else(|| {
        fail(
            1,
            format!(
                "fb word: {} has no usage/INPUT-*.md",
                folder.strip_prefix(root).unwrap_or(folder).display()
            ),
        )
    })?;
    let text = read(&sample)?;
    let (meta, body) = split_markdown(&text);
    let toa = toa_key(&meta, &body);
    let reader = reader_of(folder)?;
    let work = TempDir::new("word-blank")?;
    let out = work.path().join("body.md");
    let headings = work.path().join("headings.txt");
    write(&headings, &common_headings(root))?;
    pandoc(
        Command::new("pandoc")
            .env("FB_BLANK_TOA", toa.as_deref().unwrap_or(""))
            .env("FB_BLANK_HEADINGS", &headings)
            .arg(format!("--from={reader}"))
            .arg("--wrap=none")
            // template markers (an HTML comment block) must reach the court's filter
            .arg(format!("--to={}", with_markers(&writer_for(&reader))))
            .arg(format!(
                "--lua-filter={}",
                root.join("lib/word/blank.lua").display()
            ))
            .arg(&sample)
            .arg("-o")
            .arg(&out),
        "the template's body",
    )?;
    // the writer puts two template markers on adjacent lines, which a reader takes as one block
    let body = read(&out)?.replace("-->\n<!--", "-->\n\n<!--");
    markdown(&blank_meta(&meta, judge, toa.as_deref()), &body)
}

/// The display name of a judge profile (`<court>/judges/<slug>.yaml`, `judge.name`).
/// The display name of a judge profile (`<court>/judges/<slug>.yaml`, `judge.name`), without an honorific (some
/// profiles write "Hon. ..."), so a template prints "Hon. <name>" once.
pub fn judge_name(court: &Path, slug: &str) -> Option<String> {
    let t = std::fs::read_to_string(court.join("judges").join(format!("{slug}.yaml"))).ok()?;
    let v: Value = serde_yaml::from_str(&t).ok()?;
    let n = v["judge"]["name"].as_str()?.trim();
    let n = ["Honorable ", "Hon. ", "Judge "]
        .iter()
        .find_map(|p| n.strip_prefix(p))
        .unwrap_or(n);
    Some(n.trim().to_string())
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The document properties of a template (docProps/core.xml).
fn core_xml(title: &str, subject: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:dcterms="http://purl.org/dc/terms/" xmlns:dcmitype="http://purl.org/dc/dcmitype/" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"><dc:title>{}</dc:title><dc:subject>{}</dc:subject><dc:creator>{author}</dc:creator><cp:lastModifiedBy>{author}</cp:lastModifiedBy><cp:keywords>CourtHand; court template</cp:keywords><dc:description>{}</dc:description></cp:coreProperties>"#,
        xml_escape(title),
        xml_escape(subject),
        xml_escape(&format!(
            "Replace every [bracketed] placeholder. Check the court's current rules and the judge's orders before you file. {COPYRIGHT}"
        )),
        author = xml_escape(TEMPLATE_AUTHOR),
    )
}

/// The Word document `docx` as a Word template `dotx`: the main part's content type, and the document properties.
pub fn to_dotx(docx: &Path, dotx: &Path, title: &str, subject: &str) -> Res<()> {
    let work = TempDir::new("word-dotx")?;
    let parts = work.path().join("parts");
    crate::docxzip::unpack(docx, &parts)?;
    let ct = parts.join("[Content_Types].xml");
    let types = read(&ct)?;
    if !types.contains(DOCUMENT_CT) {
        return Err(fail(
            1,
            format!("fb word: {} has no Word main part", docx.display()),
        ));
    }
    let mut types = types.replace(DOCUMENT_CT, TEMPLATE_CT);
    let core = parts.join("docProps/core.xml");
    if !core.is_file() {
        std::fs::create_dir_all(parts.join("docProps"))
            .map_err(|e| fail(2, format!("fb word: {e}")))?;
        types = types.replace(
            "</Types>",
            r#"<Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/></Types>"#,
        );
        let rels = parts.join("_rels/.rels");
        let r = read(&rels)?;
        if !r.contains("docProps/core.xml") {
            write(
                &rels,
                &r.replace(
                    "</Relationships>",
                    r#"<Relationship Id="rIdCore" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/></Relationships>"#,
                ),
            )?;
        }
    }
    write(&ct, &types)?;
    write(&core, &core_xml(title, subject))?;
    if let Some(d) = dotx.parent() {
        std::fs::create_dir_all(d)
            .map_err(|e| fail(2, format!("fb word: {}: {e}", d.display())))?;
    }
    crate::docxzip::pack(&parts, dotx)
}

struct TemplateOpts {
    judge: Option<String>,
    keep_md: bool,
    pos: Vec<String>,
}

fn template_opts(args: &[String]) -> Res<TemplateOpts> {
    let mut o = TemplateOpts {
        judge: None,
        keep_md: false,
        pos: vec![],
    };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--judge" => {
                o.judge = Some(
                    it.next()
                        .cloned()
                        .ok_or_else(|| fail(2, "fb word: --judge needs a value"))?,
                )
            }
            "--keep-md" => o.keep_md = true,
            s if s.starts_with("--") => {
                return Err(fail(2, format!("fb word: unknown option {s}\n{USAGE}")))
            }
            _ => o.pos.push(a.clone()),
        }
    }
    if o.pos.len() != 3 {
        return Err(fail(2, USAGE));
    }
    Ok(o)
}

pub const USAGE: &str = "usage: fb word template <alias> <doctype> <out.dotx> [--judge <slug>] [--keep-md]\n       fb word library <out-dir> [--court <alias>]... [--no-judges] [--jobs N] [--keep-going]";

/// `fb word template <alias> <doctype> <out.dotx> [--judge <slug>] [--keep-md]`
pub fn template(args: &[String]) -> Res<ExitCode> {
    let o = template_opts(args)?;
    let (alias, dt, out) = (&o.pos[0], &o.pos[1], absolute(&o.pos[2])?);
    if !out
        .to_string_lossy()
        .to_ascii_lowercase()
        .ends_with(".dotx")
    {
        return Err(fail(2, "fb word: the template must end in .dotx"));
    }
    let root = repo_root()?;
    let folder = root.join(crate::filing::template_dir(&root, alias, dt)?);
    if !folder.join("docx").is_dir() {
        return Err(fail(
            1,
            format!("fb word: {alias} {dt} has no Word template yet (no docx/ folder)"),
        ));
    }
    let court = folder
        .ancestors()
        .find(|d| d.join("court.json").is_file())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| folder.clone());
    let jname =
        match &o.judge {
            Some(slug) => Some(judge_name(&court, slug).ok_or_else(|| {
                fail(1, format!("fb word: {alias} has no judge profile '{slug}'"))
            })?),
            None => None,
        };
    let md = blank_markdown(&root, &folder, dt, jname.as_deref())?;
    let work = TempDir::new("word-template")?;
    let md_path = work.path().join("template.md");
    write(&md_path, &md)?;
    if o.keep_md {
        write(&out.with_extension("md"), &md)?;
    }
    let rendered = work.path().join("template.docx.pdf");
    match &o.judge {
        Some(slug) => {
            let a = vec![
                alias.clone(),
                dt.clone(),
                md_path.display().to_string(),
                rendered.display().to_string(),
                "--judge".into(),
                slug.clone(),
                "--engine".into(),
                "docx".into(),
            ];
            let code = crate::judges::build::main(&a)?;
            if code != ExitCode::SUCCESS {
                return Ok(code);
            }
        }
        None => {
            let name = format!(".staged-template-{}.md", std::process::id());
            let stage = Staged(folder.join(&name));
            std::fs::copy(&md_path, &stage.0).map_err(|e| fail(2, format!("fb word: {e}")))?;
            crate::render::render_one(
                &root,
                "docx",
                &folder,
                Path::new(&name),
                &rendered,
                crate::render::Warnings::Deny,
            )?;
        }
    }
    let court_title = crate::word::court_name(&folder);
    let title = format!("{} {}", court_title, doctype_title(&root, dt))
        .trim()
        .to_string();
    let subject = match &jname {
        Some(n) => format!("Judge {n}"),
        None => String::new(),
    };
    to_dotx(&work.path().join("template.docx"), &out, &title, &subject)?;
    println!(
        "template : {}",
        folder.strip_prefix(&root).unwrap_or(&folder).display()
    );
    println!("dotx     : {}", out.display());
    Ok(ExitCode::SUCCESS)
}

/// The doc type's title (data/doctypes.json), else its folder name in words; a nested doc type names its parent.
pub fn doctype_title(root: &Path, dt: &str) -> String {
    let titles: Value = std::fs::read_to_string(root.join("data/doctypes.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null);
    let words = |s: &str| {
        let w = s.replace('-', " ");
        let mut c = w.chars();
        c.next()
            .map(|f| f.to_uppercase().chain(c).collect::<String>())
            .unwrap_or_default()
    };
    dt.split('/')
        .map(|part| {
            titles["doctypes"][part]["title"]
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| words(part))
        })
        .collect::<Vec<_>>()
        .join(" - ")
}

// ---------------------------------------------------------------- the library

/// One template the library makes.
#[derive(Clone, Debug)]
pub struct Item {
    pub alias: String,
    pub court_name: String,
    pub doctype: String,
    pub judge: Option<(String, String)>,
    pub file: String,
}

/// A name fit for a file or folder on Windows, macOS and Linux.
pub fn file_safe(s: &str) -> String {
    let t: String = s
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '-',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    t.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim_end_matches(['.', ' '])
        .to_string()
}

/// Every doc folder with a Word engine and a sample, by court: (alias, court folder, doc type).
fn doc_folders(root: &Path, only: &[String]) -> Res<Vec<(String, PathBuf, String)>> {
    let index: Value = serde_json::from_str(&read(&root.join("data/index.json"))?)
        .map_err(|e| fail(2, format!("fb word: data/index.json: {e}")))?;
    let by_path: std::collections::BTreeMap<String, String> = index["courts"]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(a, c)| Some((c["path"].as_str()?.to_string(), a.clone())))
        .collect();
    let mut out = vec![];
    let mut stack = vec![root.join("courts")];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir()
                && p.file_name()
                    .is_some_and(|n| n != "usage" && !n.to_string_lossy().starts_with('.'))
            {
                stack.push(p);
            }
        }
        if !d.join("docx").is_dir() || crate::filing::inputs(&d).is_empty() {
            continue;
        }
        let Some(court) = d.ancestors().find(|a| a.join("court.json").is_file()) else {
            continue;
        };
        let rel = court
            .strip_prefix(root)
            .unwrap_or(court)
            .to_string_lossy()
            .replace('\\', "/");
        let Some(alias) = by_path.get(&rel) else {
            continue;
        };
        if !only.is_empty() && !only.contains(alias) {
            continue;
        }
        if d == court {
            // a court root holds samples of several doc types
            let mut dts: Vec<String> = crate::filing::inputs(&d)
                .iter()
                .filter_map(|p| {
                    let n = p.file_name()?.to_string_lossy().into_owned();
                    crate::layout::id_of(crate::layout::INPUT, &n)
                        .and_then(crate::layout::split_id)
                        .map(|(dt, _)| dt.to_string())
                })
                .collect();
            dts.sort();
            dts.dedup();
            out.extend(
                dts.into_iter()
                    .map(|dt| (alias.clone(), court.to_path_buf(), dt)),
            );
        } else {
            let dt = d
                .strip_prefix(court)
                .unwrap_or(&d)
                .to_string_lossy()
                .replace('\\', "/");
            out.push((alias.clone(), court.to_path_buf(), dt));
        }
    }
    out.sort();
    Ok(out)
}

/// The judge profiles of a court folder that record at least one fact: (slug, display name). A judge with none gets
/// the court's template, so a copy of it under the judge's name would only look like a judge's version.
fn judges_of(court: &Path) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = std::fs::read_dir(court.join("judges"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            let slug = n.strip_suffix(".yaml")?;
            (!slug.starts_with('_')).then(|| slug.to_string())
        })
        .filter(|slug| {
            std::fs::read_to_string(court.join("judges").join(format!("{slug}.yaml")))
                .ok()
                .and_then(|t| serde_yaml::from_str::<Value>(&t).ok())
                .and_then(|v| v["facts"].as_array().map(|f| !f.is_empty()))
                .unwrap_or(false)
        })
        .filter_map(|slug| judge_name(court, &slug).map(|n| (slug, n)))
        .collect();
    v.sort();
    v
}

/// Every template of the library, with the file each goes to (relative to the library folder).
pub fn plan(root: &Path, only: &[String], judges: bool) -> Res<Vec<Item>> {
    let mut items = vec![];
    for (alias, court, dt) in doc_folders(root, only)? {
        let cname = crate::word::court_name(&court);
        let cdir = file_safe(&format!("{cname} ({alias})"));
        let dtitle = file_safe(&doctype_title(root, &dt));
        items.push(Item {
            alias: alias.clone(),
            court_name: cname.clone(),
            doctype: dt.clone(),
            judge: None,
            file: format!("{cdir}/{dtitle}.dotx"),
        });
        let folder = if dt.contains('/') || court.join(&dt).is_dir() {
            court.join(&dt)
        } else {
            court.clone()
        };
        if judges && folder.join("typst/layout.yaml").is_file() {
            for (slug, name) in judges_of(&court) {
                items.push(Item {
                    alias: alias.clone(),
                    court_name: cname.clone(),
                    doctype: dt.clone(),
                    judge: Some((slug.clone(), name.clone())),
                    file: format!("{cdir}/Judges/Judge {}/{dtitle}.dotx", file_safe(&name)),
                });
            }
        }
    }
    Ok(items)
}

const README: &str = "CourtHand Word templates
========================

One Word template (.dotx) for each court filing CourtHand knows, set to that court's rules: page size, margins,
font and size, line spacing, pleading line numbers where the court asks for them, the caption, the signature block
and the certificates. Where a judge's standing order changes the court's layout (a footnote size, a word limit), the
court's folder has a Judges folder with that judge's version.

How to use one
1. Open the .dotx file (double-click it). Word opens a new document from it, so the template itself stays as it is.
2. Replace every [bracketed] placeholder with your own text. Use Word's Heading styles for headings.
3. Check the court's current rules and the judge's orders before you file: rules change, and a template cannot know
   your case. Tables of contents and authorities, page counts and word counts are not updated as you type.

To have CourtHand format a Word document for you (the tables, the word count and the certificate filled in), use the
CourtHand app's \"Format a Word document\".

index.json lists every template: the court, the document type, the judge, and the file.

";

/// The doc folders listed in data/word-template-gaps.txt, as `<alias> <doctype>`.
fn known_gaps(root: &Path) -> std::collections::BTreeSet<String> {
    std::fs::read_to_string(root.join("data/word-template-gaps.txt"))
        .unwrap_or_default()
        .lines()
        .map(|l| {
            l.split('#')
                .next()
                .unwrap_or("")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        })
        .filter(|l| !l.is_empty())
        .collect()
}

/// `fb word library <out-dir> [--court <alias>]... [--no-judges] [--jobs N] [--keep-going]`
pub fn library(args: &[String]) -> Res<ExitCode> {
    let mut only = vec![];
    let mut judges = true;
    let mut jobs = std::thread::available_parallelism().map_or(2, |n| n.get());
    let mut keep_going = false;
    let mut pos = vec![];
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--court" => only.push(
                it.next()
                    .cloned()
                    .ok_or_else(|| fail(2, "fb word: --court needs an alias"))?,
            ),
            "--no-judges" => judges = false,
            "--keep-going" => keep_going = true,
            "--jobs" => {
                jobs = it
                    .next()
                    .and_then(|n| n.parse().ok())
                    .filter(|n| *n >= 1)
                    .ok_or_else(|| fail(2, "fb word: --jobs needs a number"))?
            }
            s if s.starts_with("--") => {
                return Err(fail(2, format!("fb word: unknown option {s}\n{USAGE}")))
            }
            _ => pos.push(a.clone()),
        }
    }
    let [out] = pos.as_slice() else {
        return Err(fail(2, USAGE));
    };
    let out = absolute(out)?;
    let root = repo_root()?;
    let items = plan(&root, &only, judges)?;
    if items.is_empty() {
        return Err(fail(1, "fb word: no doc folder with a Word engine matched"));
    }
    std::fs::create_dir_all(&out)
        .map_err(|e| fail(2, format!("fb word: {}: {e}", out.display())))?;
    let exe = std::env::current_exe().map_err(|e| fail(2, format!("fb word: {e}")))?;
    let results = run_all(&exe, &root, &out, &items, jobs);
    let mut rows = vec![];
    let mut failed = vec![];
    let mut skipped = vec![];
    let mut known = vec![];
    let gaps = known_gaps(&root);
    for (item, res) in items.iter().zip(&results) {
        let mut row = json!({
            "court": item.alias,
            "court_name": item.court_name,
            "doctype": item.doctype,
            "doctype_title": doctype_title(&root, &item.doctype),
            "file": item.file,
        });
        if let Some((slug, name)) = &item.judge {
            row["judge"] = json!(slug);
            row["judge_name"] = json!(name);
        }
        let note = |why: &str| {
            json!({
                "court": item.alias,
                "doctype": item.doctype,
                "judge": item.judge.as_ref().map(|j| j.0.clone()),
                "why": why,
            })
        };
        let gap = gaps.contains(&format!("{} {}", item.alias, item.doctype));
        match res {
            Outcome::Made if gap => failed.push(note(
                "made, but listed in data/word-template-gaps.txt: remove its line there",
            )),
            Outcome::Made => rows.push(row),
            Outcome::Skipped(why) => skipped.push(note(why)),
            Outcome::Failed(why) if gap => known.push(note(why)),
            Outcome::Failed(why) => failed.push(note(why)),
        }
    }
    let commit = Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(&root)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    let manifest = json!({
        "_comment": "CourtHand Word templates: one entry per .dotx file (file is relative to this folder). Made by `fb word library` from the court folders at commit `commit`.",
        "copyright": COPYRIGHT,
        "commit": commit,
        "templates": rows,
        "judge_needs_review": skipped,
        "known_gaps": known,
        "failed": failed,
    });
    write(
        &out.join("index.json"),
        &format!(
            "{}\n",
            serde_json::to_string_pretty(&manifest)
                .map_err(|e| fail(2, format!("fb word: {e}")))?
        ),
    )?;
    write(&out.join("README.txt"), &format!("{README}{COPYRIGHT}\n"))?;
    let made = rows.len();
    println!(
        "library  : {} ({made} templates; not made: {} judge versions a person reads first, {} known gaps, {} failed)",
        out.display(),
        skipped.len(),
        known.len(),
        failed.len()
    );
    for f in &failed {
        println!(
            "failed   : {} {}{}: {}",
            f["court"].as_str().unwrap_or(""),
            f["doctype"].as_str().unwrap_or(""),
            f["judge"]
                .as_str()
                .map(|j| format!(" --judge {j}"))
                .unwrap_or_default(),
            f["why"].as_str().unwrap_or("")
        );
    }
    Ok(if failed.is_empty() || keep_going {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    })
}

/// What became of one template.
#[derive(Debug, PartialEq)]
enum Outcome {
    Made,
    /// A judge's version the build stops on by design (a CONFLICT or an UNVERIFIED fact, docs/JUDGES.md): a person
    /// reads the order first.
    Skipped(String),
    Failed(String),
}

/// Make every item with `jobs` processes of `fb word template` at a time.
fn run_all(exe: &Path, root: &Path, out: &Path, items: &[Item], jobs: usize) -> Vec<Outcome> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let results: Vec<std::sync::Mutex<Option<Outcome>>> =
        items.iter().map(|_| std::sync::Mutex::new(None)).collect();
    std::thread::scope(|s| {
        for _ in 0..jobs.min(items.len()) {
            s.spawn(|| loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let Some(item) = items.get(i) else { break };
                let dest = out.join(&item.file);
                let _ = std::fs::remove_file(&dest);
                let mut cmd = Command::new(exe);
                cmd.current_dir(root)
                    .env("FB_ROOT", root)
                    .args(["word", "template", &item.alias, &item.doctype])
                    .arg(&dest);
                if let Some((slug, _)) = &item.judge {
                    cmd.args(["--judge", slug]);
                }
                // a multi-pass build whose page numbers did not settle (docxpass.rs) is run once more: LibreOffice's
                // layout under load is not always the same
                let mut r = Outcome::Failed("not run".into());
                for _attempt in 0..2 {
                    r = match crate::proc::capture(&mut cmd) {
                        Ok(o) if o.status.success() && dest.is_file() => Outcome::Made,
                        Ok(o) => {
                            let text = format!(
                                "{}{}",
                                String::from_utf8_lossy(&o.stdout),
                                String::from_utf8_lossy(&o.stderr)
                            );
                            match (item.judge.is_some(), judge_stop(&text)) {
                                (true, Some(w)) => Outcome::Skipped(w),
                                _ => Outcome::Failed(last_line(&text)),
                            }
                        }
                        Err(e) => Outcome::Failed(e.msg),
                    };
                    if !matches!(&r, Outcome::Failed(w) if w.contains("did not settle")) {
                        break;
                    }
                }
                eprintln!(
                    "{} {} {}{}",
                    match r {
                        Outcome::Made => "ok  ",
                        Outcome::Skipped(_) => "SKIP",
                        Outcome::Failed(_) => "FAIL",
                    },
                    item.alias,
                    item.doctype,
                    item.judge
                        .as_ref()
                        .map(|j| format!(" ({})", j.0))
                        .unwrap_or_default()
                );
                *results[i].lock().unwrap_or_else(|p| p.into_inner()) = Some(r);
            });
        }
    });
    results
        .into_iter()
        .map(|m| {
            m.into_inner()
                .unwrap_or_else(|p| p.into_inner())
                .unwrap_or_else(|| Outcome::Failed("not run".into()))
        })
        .collect()
}

/// The CONFLICT and UNVERIFIED lines of a judge's build (docs/JUDGES.md), if it stopped on one.
fn judge_stop(text: &str) -> Option<String> {
    let marked: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with("CONFLICT") || l.starts_with("UNVERIFIED"))
        .collect();
    (!marked.is_empty()).then(|| marked.join(" | "))
}

/// The last line of a failed run: its error.
fn last_line(text: &str) -> String {
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    // a Lua filter's error is the line after "Error running filter"
    if let Some(i) = lines
        .iter()
        .position(|l| l.starts_with("Error running filter"))
    {
        if let Some(l) = lines.get(i + 1) {
            return l.to_string();
        }
    }
    lines
        .iter()
        .rfind(|l| !l.is_empty())
        .map_or("failed".to_string(), |l| l.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholders_keep_the_court_and_the_switches() {
        let m = json!({
            "court": ["UNITED STATES DISTRICT COURT", "CENTRAL DISTRICT OF CALIFORNIA"],
            "case_number": "2:19-cv-09309-AB-MRWx",
            "caption": [
                {"names": ["BACKGRID USA INC., a California corporation,"], "designation": "Plaintiff,"},
                {"names": ["KATHERYN HUDSON,"], "designation": "Defendant."}
            ],
            "hearing": {"date": "March 6, 2019", "judge": "Honorable André Birotte Jr."},
            "counsel": ["A", "B", "C"],
            "paper": "reply",
            "docket": "26-cv-8973",
            "tables": true,
            "word_count": 1161,
            "chapter": 11,
            "authorities": {
                "r8": {"kind": "rule", "cite": "Fed. R. Civ. P. 8"},
                "twombly": {"kind": "case", "name": "Bell Atlantic Corp. v. Twombly", "cite": "550 U.S. 544 (2007)"}
            }
        });
        let body = "See [*Twombly*](toa:twombly).";
        let toa = toa_key(&m, body);
        assert_eq!(toa.as_deref(), Some("twombly"));
        let b = blank_meta(&m, None, toa.as_deref());
        assert_eq!(b["court"], m["court"]);
        assert_eq!(b["case_number"], json!("[Case number]"));
        assert_eq!(b["caption"][0]["names"], json!(["[Party name],"]));
        assert_eq!(b["caption"][1]["names"], json!(["[PARTY NAME],"]));
        assert_eq!(b["caption"][1]["designation"], json!("Defendant."));
        assert_eq!(b["hearing"]["date"], json!("[Date]"));
        assert_eq!(b["hearing"]["judge"], json!("[Judge]"));
        assert_eq!(b["counsel"].as_array().map(Vec::len), Some(3));
        assert_eq!(b["paper"], json!("reply"));
        assert_eq!(b["docket"], json!("[Case number]"));
        assert_eq!(b["tables"], json!(true));
        assert_eq!(b["word_count"], json!(0));
        assert_eq!(b["chapter"], json!(11));
        let a = b["authorities"].as_object().unwrap();
        assert_eq!(a.len(), 1);
        assert_eq!(a["twombly"]["name"], json!("[Case name]"));
        assert_eq!(a["twombly"]["kind"], json!("case"));
        let j = blank_meta(&m, Some("André Birotte Jr."), None);
        assert_eq!(j["hearing"]["judge"], json!("Hon. André Birotte Jr."));
        assert!(j["authorities"].as_object().unwrap().is_empty());
        // no word of the sample's parties is left
        let all = serde_json::to_string(&b).unwrap();
        assert!(!all.contains("HUDSON") && !all.contains("BACKGRID") && !all.contains("Birotte"));
    }

    #[test]
    fn what_a_court_engine_checks_keeps_its_form() {
        let m = json!({
            "lead_in": "Plaintiff Jane Roe alleges as follows:",
            "title": "COMPLAINT AND DEMAND FOR JURY TRIAL",
            "signature": {"lines": ["Telephone: (334) 241-8000", "jroe@firm.com", "Email: jroe@firm.com", "Roe: (614) 555-1212"]},
            "designation": "COUNSEL FOR DEFENDANT, ACME INC.",
            "consent": "Yes",
            "counsel": [],
            "hearing": {"time": "10:00 a.m."}
        });
        let b = blank_meta(&m, None, None);
        // "[Lead in]:" would be a link reference definition
        assert_eq!(b["lead_in"], json!("[Lead in:]"));
        assert_eq!(b["title"], json!("[TITLE] AND DEMAND FOR JURY TRIAL"));
        assert_eq!(
            b["signature"]["lines"],
            json!([
                "Telephone: (000) 000-0000",
                "[name]@[firm].com",
                "Email: [name]@[firm].com",
                "[Signature line]"
            ])
        );
        assert_eq!(b["consent"], json!("Yes"));
        assert_eq!(b["designation"], json!("[DESIGNATION]"));
        assert_eq!(b["counsel"], json!([]));
        assert_eq!(b["hearing"]["time"], json!("[Time]"));
    }

    #[test]
    fn no_cite_without_one_in_the_body() {
        let m = json!({"authorities": {"x": {"kind": "case"}}});
        assert_eq!(toa_key(&m, "No cites."), None);
    }

    #[test]
    fn a_template_names_its_author() {
        let x = core_xml("C.D. Cal. Motion & memorandum", "Judge X");
        assert!(x.contains("<dc:creator>Gleb Alikhver</dc:creator>"));
        assert!(x.contains("<cp:lastModifiedBy>Gleb Alikhver</cp:lastModifiedBy>"));
        assert_eq!(x.matches("<dc:creator>").count(), 1);
        // title, subject, keywords and description are as before
        assert!(x.contains("<dc:title>C.D. Cal. Motion &amp; memorandum</dc:title>"));
        assert!(x.contains("<dc:subject>Judge X</dc:subject>"));
        assert!(x.contains("<cp:keywords>CourtHand; court template</cp:keywords>"));
        assert!(x.contains("<dc:description>Replace every [bracketed] placeholder."));
        assert!(!x.contains("<dc:creator>CourtHand</dc:creator>"));
    }

    #[test]
    fn file_names_are_portable() {
        assert_eq!(file_safe("A/B: C?"), "A-B- C-");
        assert_eq!(file_safe("Hon.  X. "), "Hon. X");
    }

    #[test]
    fn nested_doc_types_name_their_parent() {
        let root = repo_root().unwrap();
        assert_eq!(
            doctype_title(&root, "motion-brief"),
            "Motion and supporting memorandum"
        );
        assert_eq!(
            doctype_title(&root, "san-diego-county/complaint"),
            "San diego county - Complaint"
        );
    }
}
