//! `fb word`: a Word file in, the court's formatted Word file out (docs/WORD.md).
//!
//!   fb word starter <alias> <doctype> <out.docx>
//!       A Word file to fill in: a "case details" table (Field | Value, one row per value of the doc type's sample
//!       frontmatter) and the sample's body below it (lib/word/starter.lua).
//!   fb word format <alias> <doctype> <in.docx> <out.docx> [--judge <slug> [--paper P] [--allow-unverified]]
//!       Reads the table back as the frontmatter and the rest as the body (lib/word/from-word.lua), renders it with
//!       the doc type's docx engine (or the judge's layout, `fb build --judge`) and writes `out.docx` and `out.pdf`.
//!   fb word pdf <in.docx> <out.pdf>
//!       The PDF of a .docx by the converter `fb render` uses (FB_PDF=word|soffice; engines.rs).
//!
//! The table's Field column is a path into the frontmatter: words separated by spaces, a number for the n-th item of
//! a list (`caption 2 designation`). Each paragraph or line of a Value box is one line. The sample's frontmatter
//! gives each value its shape (a list of lines, a yes/no, a number, or text), so a one-line box under a field the
//! sample writes as a list is still a list.
use crate::proc::TempDir;
use crate::{fail, repo_root, Res};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

/// The writer of the body: the doc type's own reader (`pandoc-from`, docxref.rs), so what the reader would turn into
/// something else (a `--` into a dash under `smart`, a typed `(a)` into a list under `fancy_lists`) is escaped, less
/// whatever would carry Word's own formatting through as raw markup or attributes.
pub fn writer_for(reader: &str) -> String {
    let cut = if reader.starts_with("markdown") {
        "-raw_html-raw_attribute-raw_tex-bracketed_spans-native_spans-native_divs-fenced_divs-link_attributes\
-header_attributes-inline_code_attributes-fenced_code_attributes"
    } else if reader.starts_with("commonmark_x") {
        "-raw_html-attributes"
    } else if reader.starts_with("commonmark") || reader.starts_with("gfm") {
        "-raw_html"
    } else {
        ""
    };
    format!("{reader}{cut}")
}

pub fn main(args: &[String]) -> Res<ExitCode> {
    match args.split_first() {
        Some((c, rest)) if c == "starter" => starter(rest),
        Some((c, rest)) if c == "format" => format(rest),
        Some((c, rest)) if c == "pdf" => pdf(rest),
        Some((c, rest)) if c == "template" => crate::wordlib::template(rest),
        Some((c, rest)) if c == "library" => crate::wordlib::library(rest),
        _ => Err(fail(2, USAGE)),
    }
}

const USAGE: &str = "usage: fb word starter <alias> <doctype> <out.docx>\n       fb word format <alias> <doctype> <in.docx> <out.docx> [--judge <slug> [--paper memorandum|opposition|reply] [--allow-unverified]]\n       fb word pdf <in.docx> <out.pdf>\n       fb word template <alias> <doctype> <out.dotx> [--judge <slug>] [--keep-md]\n       fb word library <out-dir> [--court <alias>]... [--no-judges] [--jobs N] [--keep-going]";

// ---------------------------------------------------------------- the table <-> frontmatter

/// One row of the case details table: the field path and the lines of its value.
pub type Row = (String, Vec<String>);

fn scalar_text(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Bool(b) => Some(if *b { "yes" } else { "no" }.to_string()),
        Value::Number(n) => Some(n.to_string()),
        Value::Null => Some(String::new()),
        _ => None,
    }
}

/// The frontmatter as table rows, in its own order.
pub fn flatten(meta: &Value) -> Vec<Row> {
    fn walk(path: &[String], v: &Value, out: &mut Vec<Row>) {
        let key = path.join(" ");
        match v {
            Value::Object(m) => m.iter().for_each(|(k, x)| {
                let mut p = path.to_vec();
                p.push(k.clone());
                walk(&p, x, out);
            }),
            Value::Array(a) if a.iter().all(|x| scalar_text(x).is_some()) => {
                out.push((key, a.iter().filter_map(scalar_text).collect()));
            }
            Value::Array(a) => a.iter().enumerate().for_each(|(i, x)| {
                let mut p = path.to_vec();
                p.push((i + 1).to_string());
                walk(&p, x, out);
            }),
            Value::String(s) if s.contains('\n') => out.push((
                key,
                s.trim_end_matches('\n')
                    .split('\n')
                    .map(str::to_string)
                    .collect(),
            )),
            other => out.push((
                key,
                scalar_text(other)
                    .into_iter()
                    .filter(|s| !s.is_empty())
                    .collect(),
            )),
        }
    }
    let mut out = Vec::new();
    if !path_is_empty(meta) {
        walk(&[], meta, &mut out);
    }
    out
}

fn path_is_empty(v: &Value) -> bool {
    matches!(v, Value::Object(m) if m.is_empty()) || v.is_null()
}

fn index(tok: &str) -> Option<usize> {
    tok.parse::<usize>().ok().filter(|n| *n >= 1)
}

/// The sample's value at `path` (a list item path falls back to the list's first item), for its shape.
fn shape_at<'a>(shape: &'a Value, path: &[&str]) -> Option<&'a Value> {
    let mut cur = shape;
    for tok in path {
        cur = match (cur, index(tok)) {
            (Value::Array(a), Some(n)) => a.get(n - 1).or_else(|| a.first())?,
            (Value::Object(m), _) => m.get(*tok)?,
            _ => return None,
        };
    }
    Some(cur)
}

fn yes_no(s: &str) -> Option<bool> {
    match s.trim().to_ascii_lowercase().as_str() {
        "yes" | "true" | "y" | "x" => Some(true),
        "no" | "false" | "n" => Some(false),
        _ => None,
    }
}

/// The value of one row, by the shape of the sample's value at the same path.
fn coerce(lines: &[String], shape: Option<&Value>) -> Value {
    let text = || Value::String(lines.join(" "));
    match shape {
        Some(Value::Array(_)) => Value::Array(lines.iter().cloned().map(Value::String).collect()),
        Some(Value::Bool(_)) => yes_no(&lines.join(" ")).map_or_else(text, Value::Bool),
        Some(Value::Number(_)) => {
            let s = lines.join(" ");
            s.trim()
                .parse::<i64>()
                .map(Value::from)
                .or_else(|_| s.trim().parse::<f64>().map(Value::from))
                .unwrap_or_else(|_| text())
        }
        // a block of markdown in one value (a list typed into the frontmatter): its lines stay lines
        Some(Value::String(s)) if s.contains('\n') => {
            let tail = if s.ends_with('\n') { "\n" } else { "" };
            Value::String(format!("{}{tail}", lines.join("\n")))
        }
        Some(_) => text(),
        None if lines.len() > 1 => Value::Array(lines.iter().cloned().map(Value::String).collect()),
        None => text(),
    }
}

/// Make `slot` a container fit for the next path token (a list for a number, else a map).
fn container_for(slot: &mut Value, next: &str) {
    let want_list = index(next).is_some();
    let ok = match slot {
        Value::Array(_) => want_list,
        Value::Object(_) => !want_list,
        _ => false,
    };
    if !ok {
        *slot = if want_list {
            Value::Array(vec![])
        } else {
            Value::Object(Map::new())
        };
    }
}

fn child<'a>(cur: &'a mut Value, tok: &str) -> &'a mut Value {
    match cur {
        Value::Array(a) => {
            let n = index(tok).unwrap_or(1);
            while a.len() < n {
                a.push(Value::Null);
            }
            &mut a[n - 1]
        }
        Value::Object(m) => m.entry(tok.to_string()).or_insert(Value::Null),
        _ => unreachable!("container_for made it a container"),
    }
}

fn compact(v: &mut Value) {
    match v {
        Value::Array(a) => {
            a.iter_mut().for_each(compact);
            a.retain(|x| !x.is_null());
        }
        Value::Object(m) => {
            m.values_mut().for_each(compact);
            m.retain(|_, x| !x.is_null());
        }
        _ => {}
    }
}

/// The table rows as frontmatter; a row with an empty value is left out.
pub fn unflatten(rows: &[Row], shape: &Value) -> Res<Value> {
    let mut root = Value::Object(Map::new());
    for (key, lines) in rows {
        let path: Vec<&str> = key.split_whitespace().collect();
        // an empty box: left out, unless the samples have the field (a template may require it, empty or not)
        let listy = matches!(
            shape_at(shape, &path),
            Some(Value::Array(_) | Value::String(_))
        );
        if path.is_empty() || (lines.is_empty() && !listy) {
            continue;
        }
        if index(path[0]).is_some() {
            return Err(fail(
                1,
                format!(
                    "fb word: the field '{key}' starts with a number; a field starts with its name"
                ),
            ));
        }
        let mut cur = &mut root;
        for (i, tok) in path.iter().enumerate() {
            if i + 1 == path.len() {
                let slot = child(cur, tok);
                *slot = coerce(lines, shape_at(shape, &path));
            } else {
                let slot = child(cur, tok);
                container_for(slot, path[i + 1]);
                cur = slot;
            }
        }
    }
    compact(&mut root);
    Ok(root)
}

// ---------------------------------------------------------------- files

/// The frontmatter (as JSON) and the body of a markdown file with a YAML frontmatter block.
pub fn split_markdown(md: &str) -> (Value, String) {
    let meta = md
        .strip_prefix("---")
        .map(|r| r.trim_start_matches([' ', '\t']))
        .and_then(|r| r.strip_prefix("\r\n").or_else(|| r.strip_prefix('\n')))
        .and_then(|r| r.find("\n---").map(|e| &r[..e]))
        .and_then(|y| serde_yaml::from_str::<Value>(y).ok())
        .filter(Value::is_object)
        .unwrap_or(Value::Object(Map::new()));
    let body = md
        .strip_prefix("---")
        .and_then(|r| r.find("\n---").map(|e| &r[e + 4..]))
        .map(|r| r.split_once('\n').map_or("", |(_, b)| b))
        .unwrap_or(md);
    (meta, body.to_string())
}

/// The markdown fb renders: the frontmatter as YAML, then the body.
pub fn markdown(meta: &Value, body: &str) -> Res<String> {
    let yaml = serde_yaml::to_string(meta).map_err(|e| fail(2, format!("fb word: {e}")))?;
    Ok(format!("---\n{}---\n\n{}", yaml, body.trim_start()))
}

fn no_inputs(root: &Path, folder: &Path) -> crate::Fail {
    fail(
        1,
        format!(
            "fb word: {} has no usage/INPUT-*.md",
            folder.strip_prefix(root).unwrap_or(folder).display()
        ),
    )
}

/// The sample a starter is made from: a fictional one (an INPUT with no FILED-EXAMPLE of the same id) when the doc
/// type has one, so the starter carries no real party's name; else the first.
fn starter_sample(root: &Path, folder: &Path) -> Res<PathBuf> {
    let all = crate::filing::inputs(folder);
    let fictional = all.iter().find(|p| {
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let id = name.trim_start_matches("INPUT-").trim_end_matches(".md");
        !folder
            .join("usage")
            .join(format!("FILED-EXAMPLE-{id}.pdf"))
            .is_file()
    });
    fictional
        .or(all.first())
        .cloned()
        .ok_or_else(|| no_inputs(root, folder))
}

/// Every key of `b` that `a` lacks, added, recursively (the first sample's value wins where both have one).
fn merge_shape(a: &mut Value, b: &Value) {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            for (k, v) in y {
                match x.get_mut(k) {
                    Some(have) => merge_shape(have, v),
                    None => {
                        x.insert(k.clone(), v.clone());
                    }
                }
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            if let (Some(first), Some(other)) = (x.first_mut(), y.first()) {
                merge_shape(first, other);
            } else if x.is_empty() {
                x.extend(y.iter().take(1).cloned());
            }
        }
        _ => {}
    }
}

/// The shape of the doc type's frontmatter: every sample's frontmatter, merged.
fn shape_of(root: &Path, folder: &Path) -> Res<Value> {
    let all = crate::filing::inputs(folder);
    if all.is_empty() {
        return Err(no_inputs(root, folder));
    }
    let mut shape = Value::Object(Map::new());
    for p in all {
        merge_shape(&mut shape, &split_markdown(&read(&p)?).0);
    }
    Ok(shape)
}

pub(crate) fn reader_of(folder: &Path) -> Res<String> {
    let d = folder.join("docx");
    if d.is_dir() {
        crate::docxref::pandoc_from(&d)
    } else {
        Ok("markdown+smart".to_string())
    }
}

pub(crate) fn read(p: &Path) -> Res<String> {
    std::fs::read_to_string(p).map_err(|e| fail(2, format!("fb word: {}: {e}", p.display())))
}

pub(crate) fn write(p: &Path, s: &str) -> Res<()> {
    std::fs::write(p, s).map_err(|e| fail(2, format!("fb word: {}: {e}", p.display())))
}

pub(crate) fn absolute(p: &str) -> Res<PathBuf> {
    let p = PathBuf::from(p);
    if p.is_absolute() {
        return Ok(p);
    }
    Ok(std::env::current_dir()
        .map_err(|e| fail(2, format!("fb word: {e}")))?
        .join(p))
}

pub(crate) fn pandoc(cmd: &mut Command, what: &str) -> Res<()> {
    let o = crate::proc::capture(cmd)?;
    eprint!("{}", String::from_utf8_lossy(&o.stderr));
    if o.status.success() {
        Ok(())
    } else {
        Err(fail(1, format!("fb word: pandoc failed ({what})")))
    }
}

/// Visible borders on the starter's case details table (pandoc's default table style draws none). w:tblBorders
/// goes before w:tblLayout, w:tblCellMar and w:tblLook in w:tblPr (CT_TblPr's sequence).
fn border_tables(doc: &str) -> String {
    const B: &str = r#"<w:tblBorders><w:top w:val="single" w:sz="4" w:space="0" w:color="808080"/><w:left w:val="single" w:sz="4" w:space="0" w:color="808080"/><w:bottom w:val="single" w:sz="4" w:space="0" w:color="808080"/><w:right w:val="single" w:sz="4" w:space="0" w:color="808080"/><w:insideH w:val="single" w:sz="4" w:space="0" w:color="808080"/><w:insideV w:val="single" w:sz="4" w:space="0" w:color="808080"/></w:tblBorders>"#;
    let mut out = String::with_capacity(doc.len() + 1024);
    let mut rest = doc;
    while let Some(s) = rest.find("<w:tblPr>") {
        let Some(e) = rest[s..].find("</w:tblPr>").map(|e| s + e) else {
            break;
        };
        let pr = &rest[s..e];
        let at = [
            "<w:tblLayout",
            "<w:tblCellMar",
            "<w:tblLook",
            "<w:tblCaption",
            "<w:tblDescription",
        ]
        .iter()
        .filter_map(|t| pr.find(t))
        .min()
        .unwrap_or(pr.len());
        out.push_str(&rest[..s]);
        if pr.contains("<w:tblBorders") {
            out.push_str(pr);
        } else {
            out.push_str(&pr[..at]);
            out.push_str(B);
            out.push_str(&pr[at..]);
        }
        rest = &rest[e..];
    }
    out.push_str(rest);
    out
}

pub(crate) fn court_name(folder: &Path) -> String {
    let mut d = Some(folder);
    while let Some(p) = d {
        if let Some(v) = std::fs::read_to_string(p.join("court.json"))
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        {
            if let Some(n) = v.get("name").and_then(Value::as_str) {
                return n.to_string();
            }
        }
        d = p.parent();
    }
    String::new()
}

// ---------------------------------------------------------------- verbs

/// `fb word starter <alias> <doctype> <out.docx>`
fn starter(args: &[String]) -> Res<ExitCode> {
    let mut pos = Vec::new();
    let mut from: Option<String> = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--sample" => {
                from = Some(
                    it.next()
                        .cloned()
                        .ok_or_else(|| fail(2, "fb word: --sample needs a markdown file"))?,
                )
            }
            s if s.starts_with("--") => {
                return Err(fail(2, format!("fb word: unknown option {s}\n{USAGE}")))
            }
            _ => pos.push(a.clone()),
        }
    }
    let [alias, dt, out] = pos.as_slice() else {
        return Err(fail(2, USAGE));
    };
    let root = repo_root()?;
    let folder = root.join(crate::filing::template_dir(&root, alias, dt)?);
    let sample = match &from {
        Some(p) => absolute(p)?,
        None => starter_sample(&root, &folder)?,
    };
    let (meta, _) = split_markdown(&read(&sample)?);
    let out = absolute(out)?;
    if out.exists() {
        return Err(fail(
            1,
            format!(
                "fb word: {} exists; pick another name (a draft is never overwritten)",
                out.display()
            ),
        ));
    }
    let work = TempDir::new("word-starter")?;
    let rows: Vec<Value> = flatten(&meta)
        .into_iter()
        .map(|(k, v)| serde_json::json!([k, v]))
        .collect();
    let rows_path = work.path().join("rows.json");
    write(&rows_path, &Value::Array(rows).to_string())?;
    let title = format!("{} {}", court_name(&folder), dt).trim().to_string();
    let made = work.path().join("starter.docx");
    pandoc(
        Command::new("pandoc")
            .env("FB_WORD_ROWS", &rows_path)
            .env("FB_WORD_TITLE", &title)
            .arg(format!("--from={}", reader_of(&folder)?))
            .arg(&sample)
            .arg("--to=docx")
            .arg(format!(
                "--lua-filter={}",
                root.join("lib/word/starter.lua").display()
            ))
            .arg("-o")
            .arg(&made),
        "starter",
    )?;
    let parts = work.path().join("parts");
    crate::docxzip::unpack(&made, &parts)?;
    let dp = parts.join("word/document.xml");
    write(&dp, &border_tables(&read(&dp)?))?;
    crate::docxzip::pack(&parts, &made)?;
    if let Some(dir) = out.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| fail(2, format!("fb word: {}: {e}", dir.display())))?;
    }
    std::fs::copy(&made, &out).map_err(|e| fail(2, format!("fb word: {}: {e}", out.display())))?;
    println!(
        "template : {}",
        folder.strip_prefix(&root).unwrap_or(&folder).display()
    );
    println!("starter  : {}", out.display());
    println!("next     : fill in the table and replace the sample text, then: fb word format {alias} {dt} <your.docx> <formatted.docx>");
    println!("note     : replace every party, fact and cite of the sample with your own.");
    Ok(ExitCode::SUCCESS)
}

struct FormatOpts {
    judge: Option<String>,
    paper: Option<String>,
    allow_unverified: bool,
    keep_md: bool,
    pos: Vec<String>,
}

fn format_opts(args: &[String]) -> Res<FormatOpts> {
    let mut o = FormatOpts {
        judge: None,
        paper: None,
        allow_unverified: false,
        keep_md: false,
        pos: vec![],
    };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = |name: &str| {
            it.next()
                .cloned()
                .ok_or_else(|| fail(2, format!("fb word: {name} needs a value")))
        };
        match a.as_str() {
            "--judge" => o.judge = Some(value("--judge")?),
            "--paper" => o.paper = Some(value("--paper")?),
            "--allow-unverified" => o.allow_unverified = true,
            "--keep-md" => o.keep_md = true,
            s if s.starts_with("--") => {
                return Err(fail(2, format!("fb word: unknown option {s}\n{USAGE}")))
            }
            _ => o.pos.push(a.clone()),
        }
    }
    if o.pos.len() != 4 {
        return Err(fail(2, USAGE));
    }
    if o.judge.is_none() && (o.paper.is_some() || o.allow_unverified) {
        return Err(fail(
            2,
            "fb word: --paper and --allow-unverified go with --judge",
        ));
    }
    Ok(o)
}

/// The markdown of a filled-in Word file: the case details table as frontmatter (shaped by the doc type's sample
/// frontmatter), the rest as the body.
pub fn word_to_markdown(
    root: &Path,
    docx: &Path,
    shape: &Value,
    reader: &str,
    work: &Path,
) -> Res<String> {
    let rows_path = work.join("rows-out.json");
    let body_path = work.join("body.md");
    pandoc(
        Command::new("pandoc")
            .env("FB_WORD_ROWS_OUT", &rows_path)
            .args(["--from=docx", "--wrap=none"])
            .arg(format!("--to={}", writer_for(reader)))
            .arg(format!(
                "--lua-filter={}",
                root.join("lib/word/from-word.lua").display()
            ))
            .arg(docx)
            .arg("-o")
            .arg(&body_path),
        "reading the Word file",
    )?;
    let got: Value =
        serde_json::from_str(&read(&rows_path)?).map_err(|e| fail(2, format!("fb word: {e}")))?;
    if got["found"] != Value::Bool(true) {
        return Err(fail(
            1,
            format!(
                "fb word: {} has no case details table (a table whose first row is Field | Value). \
                 Start from a starter (fb word starter <alias> <doctype> <out.docx>) or paste its table above your text.",
                docx.display()
            ),
        ));
    }
    let rows: Vec<Row> = got["rows"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| {
            let k = r.get(0)?.as_str()?.to_string();
            // an empty box comes as `{}` (an empty Lua table encodes as an object)
            let v = r
                .get(1)
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|x| x.as_str().map(str::to_string))
                .collect();
            Some((k, v))
        })
        .collect();
    let meta = unflatten(&rows, shape)?;
    markdown(&meta, &read(&body_path)?)
}

/// `out` with its extension replaced: `brief.docx` -> `brief.pdf`.
fn sibling(out: &Path, ext: &str) -> PathBuf {
    out.with_extension(ext)
}

/// A staged copy of the filing inside the doc folder (pandoc and typst read it relative to the folder), removed on drop.
pub(crate) struct Staged(pub(crate) PathBuf);
impl Drop for Staged {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// `fb word format <alias> <doctype> <in.docx> <out.docx> [--judge <slug> [--paper P] [--allow-unverified]]`
fn format(args: &[String]) -> Res<ExitCode> {
    let o = format_opts(args)?;
    let (alias, dt, input, out) = (
        &o.pos[0],
        &o.pos[1],
        absolute(&o.pos[2])?,
        absolute(&o.pos[3])?,
    );
    if !out
        .to_string_lossy()
        .to_ascii_lowercase()
        .ends_with(".docx")
    {
        return Err(fail(2, "fb word: the output must end in .docx"));
    }
    if input == out {
        return Err(fail(
            2,
            "fb word: the output would replace the input; pick another name",
        ));
    }
    let root = repo_root()?;
    let folder = root.join(crate::filing::template_dir(&root, alias, dt)?);
    if !folder.join("docx").is_dir() {
        return Err(fail(
            1,
            format!("fb word: {alias} {dt} has no Word template yet (no docx/ folder)"),
        ));
    }
    let shape = shape_of(&root, &folder)?;
    let work = TempDir::new("word-format")?;
    let md = word_to_markdown(&root, &input, &shape, &reader_of(&folder)?, work.path())?;
    let md_path = work.path().join("filing.md");
    write(&md_path, &md)?;
    if o.keep_md {
        write(&sibling(&out, "md"), &md)?;
    }
    let rendered = work.path().join("filing.docx.pdf");
    match &o.judge {
        Some(slug) => {
            let mut a = vec![
                alias.clone(),
                dt.clone(),
                md_path.display().to_string(),
                rendered.display().to_string(),
                "--judge".into(),
                slug.clone(),
                "--engine".into(),
                "docx".into(),
            ];
            if let Some(p) = &o.paper {
                a.extend(["--paper".into(), p.clone()]);
            }
            if o.allow_unverified {
                a.push("--allow-unverified".into());
            }
            let code = crate::judges::build::main(&a)?;
            if code != ExitCode::SUCCESS {
                return Ok(code);
            }
        }
        None => {
            let name = format!(".staged-word-{}.md", std::process::id());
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
    let docx = work.path().join("filing.docx");
    if let Some(dir) = out.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| fail(2, format!("fb word: {}: {e}", dir.display())))?;
    }
    std::fs::copy(&docx, &out).map_err(|e| fail(2, format!("fb word: {}: {e}", out.display())))?;
    let pdf = sibling(&out, "pdf");
    std::fs::copy(&rendered, &pdf)
        .map_err(|e| fail(2, format!("fb word: {}: {e}", pdf.display())))?;
    println!(
        "template : {}",
        folder.strip_prefix(&root).unwrap_or(&folder).display()
    );
    println!("word     : {}", out.display());
    println!(
        "pdf      : {} ({}, {} pages)",
        pdf.display(),
        crate::engines::pdf_backend_name(),
        crate::proc::pdf_pages(&pdf)
    );
    Ok(ExitCode::SUCCESS)
}

/// `fb word pdf <in.docx> <out.pdf>`
fn pdf(args: &[String]) -> Res<ExitCode> {
    let [input, out] = args else {
        return Err(fail(2, USAGE));
    };
    let work = TempDir::new("word-pdf")?;
    let out = absolute(out)?;
    crate::engines::convert(&absolute(input)?, &out, work.path())?;
    println!("{}", out.display());
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample() -> Value {
        json!({
            "case_number": "16-cv-7189-LB",
            "court": ["UNITED STATES DISTRICT COURT", "NORTHERN DISTRICT OF CALIFORNIA"],
            "caption": [
                {"names": ["A,"], "designation": "Plaintiff,"},
                {"names": ["B,", "C,"], "designation": "Defendants."}
            ],
            "hearing": {"date": "May 25, 2017", "judge": "Hon. L. B."},
            "tables": true,
            "word_limit": 7000,
            "authorities": {"iqbal": {"kind": "case", "name": "Ashcroft v. Iqbal"}}
        })
    }

    #[test]
    fn flatten_then_unflatten_is_the_identity() {
        let s = sample();
        let rows = flatten(&s);
        assert_eq!(
            rows[0],
            ("case_number".to_string(), vec!["16-cv-7189-LB".to_string()])
        );
        assert!(rows
            .iter()
            .any(|(k, v)| k == "caption 2 names" && v.len() == 2));
        assert!(rows
            .iter()
            .any(|(k, v)| k == "tables" && v == &vec!["yes".to_string()]));
        assert!(rows.iter().any(|(k, _)| k == "authorities iqbal name"));
        assert_eq!(unflatten(&rows, &s).unwrap(), s);
    }

    #[test]
    fn the_sample_shapes_each_value() {
        let s = sample();
        let rows: Vec<Row> = vec![
            ("court".into(), vec!["ONE LINE COURT".into()]),
            ("caption 1 names".into(), vec!["Jane Roe,".into()]),
            ("caption 3 names".into(), vec!["X,".into()]),
            ("tables".into(), vec!["No".into()]),
            ("word_limit".into(), vec!["4200".into()]),
            ("new_field".into(), vec!["a".into(), "b".into()]),
            ("hearing date".into(), vec![]),
        ];
        let m = unflatten(&rows, &s).unwrap();
        assert_eq!(m["court"], json!(["ONE LINE COURT"]));
        assert_eq!(m["caption"][0]["names"], json!(["Jane Roe,"]));
        assert_eq!(m["caption"][1]["names"], json!(["X,"]));
        assert_eq!(m["tables"], json!(false));
        assert_eq!(m["word_limit"], json!(4200));
        assert_eq!(m["new_field"], json!(["a", "b"]));
        assert_eq!(m["hearing"], json!({"date": ""}));
        let none = unflatten(&[("not_in_sample".into(), vec![])], &s).unwrap();
        assert!(none.get("not_in_sample").is_none());
    }

    #[test]
    fn a_field_must_start_with_a_name() {
        assert!(unflatten(&[("1 x".into(), vec!["a".into()])], &json!({})).is_err());
    }

    #[test]
    fn split_and_join_markdown() {
        let (m, b) = split_markdown("---\na: \"x\"\nb: [1, 2]\n---\n\n# Head\n\nText.\n");
        assert_eq!(m, json!({"a": "x", "b": [1, 2]}));
        assert_eq!(b, "\n# Head\n\nText.\n");
        let md = markdown(&m, &b).unwrap();
        assert!(md.starts_with("---\na: x\n"));
        assert!(md.ends_with("---\n\n# Head\n\nText.\n"));
    }

    #[test]
    fn borders_go_before_the_table_look() {
        let d = r#"<w:tbl><w:tblPr><w:tblStyle w:val="Table" /><w:tblW w:type="pct" w:w="5000" /><w:tblLook w:firstRow="1" /></w:tblPr></w:tbl>"#;
        let b = border_tables(d);
        let i = b.find("<w:tblBorders>").unwrap();
        assert!(i > b.find("<w:tblW").unwrap() && i < b.find("<w:tblLook").unwrap());
        assert_eq!(border_tables(&b), b);
    }
}
