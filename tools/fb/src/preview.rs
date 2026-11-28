//! `fb preview [--base REF] [--head REF] [--engine typst|latex|docx] [--pages N] [--out DIR] [--url-prefix URL]`:
//! page images of every committed `usage/OUTPUT-<id>.<engine>.pdf` the branch changes, for a pull request.
//! Each changed page is one image of four tiles in two rows:
//!   top row     BEFORE  = the OUTPUT at the merge base of BASE and HEAD
//!               AFTER   = the OUTPUT at HEAD
//!   bottom row  CHANGES = red: before only, green: after only, black: both (red multiplied over green)
//!               REAL FILED EXAMPLE = the same-id FILED-EXAMPLE page sharing the most words with the after page
//!                         (as `fb overlay` pairs)
//! A doc folder whose template sources changed but whose OUTPUTs are byte-identical is listed as no visual change.
//! Pages whose before and after rasters are identical are skipped; at most N changed pages (default 3) per OUTPUT.
//! PDFs are read from git (`git show <rev>:<path>`), not the working tree, so any two refs can be compared.
//! Writes `<out>/<doc path>/PREVIEW-<id>-p<page>.png`, `<out>/manifest.tsv` (doc, id, page, status, png) and
//! `<out>/comment.md` (a PR comment; image links are `<url-prefix>/<png>`). Default out: `.overlay/preview/`.
use crate::diff::{diff_measured, Report, Tol, GATES};
use crate::measure::{self, Measured, Page};
use crate::overlay::{all_words, best_page};
use crate::proc::{capture, pdf_pages, TempDir};
use crate::{fail, repo_root, Res};
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

const DPI: &str = "72";
const OLD: &str = "red";
const NEW: &str = "#00a000";
/// How far apart two inked pixels may be and still match, for the ink comparison: a 2 px disk, about 2 pt at DPI 72.
const NEAR: &str = "Disk:2";
const MARKER: &str = "<!-- fb-preview -->";

const CLI: &str = "usage: fb preview [--base REF] [--head REF] [--engine typst|latex|docx] [--pages N] [--out DIR] [--url-prefix URL]";

struct Opts {
    base: String,
    head: String,
    engine: String,
    pages: usize,
    out: Option<PathBuf>,
    prefix: String,
}

fn opts(args: &[String]) -> Res<Opts> {
    let mut o = Opts {
        base: "origin/master".into(),
        head: "HEAD".into(),
        engine: "typst".into(),
        pages: 3,
        out: None,
        prefix: ".".into(),
    };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut v = || it.next().cloned().ok_or_else(|| fail(2, CLI));
        match a.as_str() {
            "--base" => o.base = v()?,
            "--head" => o.head = v()?,
            "--engine" => o.engine = v()?,
            "--pages" => o.pages = v()?.parse().map_err(|_| fail(2, CLI))?,
            "--out" => o.out = Some(v()?.into()),
            "--url-prefix" => o.prefix = v()?.trim_end_matches('/').to_string(),
            _ => return Err(fail(2, CLI)),
        }
    }
    match o.engine.as_str() {
        "typst" | "latex" | "docx" => Ok(o),
        _ => Err(fail(2, CLI)),
    }
}

/// The OUTPUT pdf suffix of an engine: the docx engine is compared through its LibreOffice pdf.
fn suffix(engine: &str) -> String {
    match engine {
        "docx" => ".docx.pdf".into(),
        e => format!(".{e}.pdf"),
    }
}

/// `(doc dir, id)` of a changed path that is a committed OUTPUT pdf of `engine`.
fn output_of(path: &str, engine: &str) -> Option<(String, String)> {
    let (usage, file) = path.rsplit_once('/')?;
    let doc = usage.strip_suffix("/usage")?;
    let id = file
        .strip_prefix("OUTPUT-")?
        .strip_suffix(&suffix(engine))?;
    (path.starts_with("courts/") && !id.is_empty()).then(|| (doc.to_string(), id.to_string()))
}

pub(crate) fn git(root: &Path, args: &[&str]) -> Res<Vec<u8>> {
    let o = capture(Command::new("git").arg("-C").arg(root).args(args))?;
    o.status.success().then_some(o.stdout).ok_or_else(|| {
        fail(
            1,
            format!(
                "fb preview: git {} failed: {}",
                args.join(" "),
                String::from_utf8_lossy(&o.stderr).trim()
            ),
        )
    })
}

/// `rev:path` written to `dst`, or None when the path does not exist at `rev`.
fn blob(root: &Path, rev: &str, path: &str, dst: &Path) -> Res<Option<PathBuf>> {
    match git(root, &["show", &format!("{rev}:{path}")]) {
        Ok(b) => std::fs::write(dst, b)
            .map(|_| Some(dst.to_path_buf()))
            .map_err(|e| fail(2, format!("fb preview: {}: {e}", dst.display()))),
        Err(_) => Ok(None),
    }
}

fn run(cmd: &mut Command, what: &str) -> Res<()> {
    let o = capture(cmd)?;
    o.status.success().then_some(()).ok_or_else(|| {
        fail(
            1,
            format!(
                "fb preview: {what} failed: {}",
                String::from_utf8_lossy(&o.stderr).trim()
            ),
        )
    })
}

/// Page `page` of `pdf` as a grayscale png at `stem`.png.
fn raster(pdf: &Path, page: usize, stem: &Path) -> Res<PathBuf> {
    let p = page.to_string();
    run(
        Command::new("pdftoppm")
            .args([
                "-r",
                DPI,
                "-gray",
                "-png",
                "-singlefile",
                "-f",
                &p,
                "-l",
                &p,
            ])
            .arg(pdf)
            .arg(stem),
        "pdftoppm",
    )?;
    Ok(stem.with_extension("png"))
}

/// A tile: `img` (or a blank page of `geo` when absent) under a caption.
fn tile(img: Option<&Path>, geo: &str, caption: &str, font: &Path, dst: &Path) -> Res<()> {
    let mut c = Command::new("magick");
    match img {
        Some(i) => c.arg(i),
        None => c.args(["-size", geo, "xc:#eeeeee"]),
    };
    run(
        c.args(["-bordercolor", "gray70", "-border", "1"])
            .args([
                "-gravity",
                "north",
                "-background",
                "white",
                "-splice",
                "0x30",
            ])
            .arg("-font")
            .arg(font)
            .args([
                "-pointsize",
                "17",
                "-fill",
                "black",
                "-annotate",
                "+0+5",
                caption,
            ])
            .arg(dst),
        "magick",
    )
}

/// The red/green tile: `old` tinted red multiplied over `new` tinted green, both at the geometry of `new` (or `old`).
fn diff_tile(old: Option<&Path>, new: Option<&Path>, geo: &str, t: &Path) -> Res<PathBuf> {
    let tint = |src: Option<&Path>, color: &str, dst: &Path| -> Res<()> {
        let mut c = Command::new("magick");
        match src {
            Some(s) => c.arg(s).args(["-resize", &format!("{geo}!")]),
            None => c.args(["-size", geo, "xc:white"]),
        };
        run(
            c.args(["+level-colors", &format!("{color},white")])
                .arg(dst),
            "magick",
        )
    };
    let (r, g, d) = (t.join("r.png"), t.join("g.png"), t.join("d.png"));
    tint(old, OLD, &r)?;
    tint(new, NEW, &g)?;
    run(
        Command::new("magick")
            .arg(&g)
            .arg(&r)
            .args(["-compose", "multiply", "-composite"])
            .arg(&d),
        "magick",
    )?;
    Ok(d)
}

/// The four tile titles, in layout order: row 1 before | after, row 2 changes | filed example.
fn captions(page: usize, nb: usize, na: usize, filed: usize, nf: usize) -> [String; 4] {
    let side = |who: &str, n: usize| match page <= n {
        true => format!("{who} THIS PR: page {page} of {n}"),
        false => format!("{who} THIS PR: no page {page}"),
    };
    [
        side("BEFORE", nb),
        side("AFTER", na),
        "CHANGES: red = removed, green = added, black = same".to_string(),
        match filed {
            0 => "REAL FILED EXAMPLE: none for this sample".to_string(),
            n => format!("REAL FILED EXAMPLE: page {n} of {nf} (closest text)"),
        },
    ]
}

/// The doc folder's `eval.yaml` params.pleading_lines at `rev` (0: not pleading paper), as the checks read it, so the
/// margin line numbers are page furniture and not text.
fn pleading_lines(root: &Path, rev: &str, doc: &str) -> usize {
    git(root, &["show", &format!("{rev}:{doc}/eval.yaml")])
        .ok()
        .and_then(|b| serde_yaml::from_slice::<serde_yaml::Value>(&b).ok())
        .and_then(|v| v["params"]["pleading_lines"].as_u64())
        .map_or(0, |n| n as usize)
}

/// `fb diff` of `ours` against the filed pages it was transcribed from: each of our pages is paired with the filed page
/// sharing the most words (as the images pair them), so a sample that transcribes part of a long filing is compared
/// with those pages and not failed on page count. Our pages with no matching filed page are left out. None when
/// either PDF cannot be measured or no page matches.
fn diff_paired(filed: &Path, ours: &Path, pleading: usize) -> Option<Report> {
    let (ex, us) = (
        measure::load_pleading(filed, pleading).ok()?,
        measure::load_pleading(ours, pleading).ok()?,
    );
    let (fw, uw) = (all_words(filed).ok()?, all_words(ours).ok()?);
    let pairs: Vec<(Page, Page)> = uw
        .iter()
        .zip(&us.pages)
        .filter_map(|(w, u)| {
            let j = best_page(w, &fw).1;
            Some((ex.pages.get(j.checked_sub(1)?)?.clone(), u.clone()))
        })
        .collect();
    if pairs.is_empty() {
        return None;
    }
    let (e, u): (Vec<Page>, Vec<Page>) = pairs.into_iter().unzip();
    Some(diff_measured(
        &Measured { pages: e, ..ex },
        &Measured { pages: u, ..us },
        &Tol::load(),
    ))
}

/// Ink compared with the filed example, informational only (it gates nothing): (ink pixels with no ink of the other
/// side within NEAR, ink pixels of both sides) for each of our pages (1-based), each against the filed page sharing the most words (the
/// pairing the images use; a page with no matching filed page is left out). Both pages are rastered at DPI,
/// thresholded at 50%, the filed page scaled to ours. None when nothing could be measured.
fn ink_counts(
    ours: &Path,
    filed: &Path,
    fw: &[BTreeSet<String>],
    t: &Path,
    tag: &str,
) -> Option<Vec<(usize, f64, f64)>> {
    let uw = all_words(ours).ok()?;
    uw.iter()
        .enumerate()
        .filter(|(_, w)| best_page(w, fw).1 > 0)
        .map(|(i, w)| {
            let j = best_page(w, fw).1;
            let a = raster(ours, i + 1, &t.join(format!("ink-{tag}-{i}"))).ok()?;
            let b = raster(filed, j, &t.join(format!("ink-{tag}-f{i}"))).ok()?;
            let geo = geometry(&a).ok()?;
            let (gw, gh) = geo.split_once('x')?;
            let area = gw.parse::<f64>().ok()? * gh.parse::<f64>().ok()?;
            // images 0 and 1: the two pages thresholded (ink black); 2 and 3: the same with ink grown by NEAR.
            // fx clamps to [0, 1], so a sum of two 0/1 terms is halved and the count doubled back.
            let count = |expr: &str| -> Option<f64> {
                let mut c = Command::new("magick");
                c.arg(&a).args(["-threshold", "50%", "("]).arg(&b);
                c.args(["-resize", &format!("{geo}!"), "-threshold", "50%", ")"]);
                c.args(["(", "-clone", "0", "-morphology", "Erode", NEAR, ")"]);
                c.args(["(", "-clone", "1", "-morphology", "Erode", NEAR, ")"]);
                let o = capture(c.args(["-fx", expr, "-format", "%[fx:mean]", "info:"])).ok()?;
                String::from_utf8_lossy(&o.stdout)
                    .trim()
                    .parse::<f64>()
                    .ok()
                    .map(|m| 2.0 * m * area)
            };
            let lone = count("((u[0]<0.5)*(u[3]>0.5)+(u[1]<0.5)*(u[2]>0.5))/2")?;
            let ink = count("((u[0]<0.5)+(u[1]<0.5))/2")?;
            Some((i + 1, lone, ink))
        })
        .collect()
}

/// The (lone ink, all ink) of the pages `keep` selects; None when they hold no ink.
fn ink_sum(
    pages: Option<&Vec<(usize, f64, f64)>>,
    keep: &dyn Fn(usize) -> bool,
) -> Option<(f64, f64)> {
    let (x, u) = pages?
        .iter()
        .filter(|(p, _, _)| keep(*p))
        .fold((0.0, 0.0), |(x, u), (_, a, b)| (x + a, u + b));
    (u > 0.0).then_some((x, u))
}

/// One side-by-side of the ink measure: `BEFORE x%; AFTER y%; change` for (lone ink, all ink) pairs.
fn ink_pair(before: Option<(f64, f64)>, after: Option<(f64, f64)>) -> String {
    let pct = |c: Option<(f64, f64)>| c.map(|(x, u)| 100.0 * x / u);
    let show = |p: Option<f64>| p.map_or("not measured".to_string(), |p| format!("{p:.1}%"));
    let (b, a) = (pct(before), pct(after));
    let change = match (b, a) {
        (Some(b), Some(a)) => match a - b {
            d if d < -0.05 => format!("{d:+.1} points (closer)"),
            d if d > 0.05 => format!("{d:+.1} points (further)"),
            _ => "0.0 points (no change)".to_string(),
        },
        _ => "no comparison".to_string(),
    };
    format!(
        "BEFORE {}; AFTER {}; this PR: **{change}**",
        show(b),
        show(a)
    )
}

/// The informational ink paragraph: the whole document, then only the pages this PR changed.
fn ink_line(
    whole: [Option<(f64, f64)>; 2],
    changed: [Option<(f64, f64)>; 2],
    pages: &[usize],
) -> String {
    let list = pages
        .iter()
        .map(usize::to_string)
        .collect::<Vec<_>>()
        .join(", ");
    let part = match pages.is_empty() {
        true => String::new(),
        false => format!(
            " Pages this PR changed (p. {list}): {}.",
            ink_pair(changed[0], changed[1])
        ),
    };
    format!(
        "Ink mismatch with the filed example (informational, gates nothing; ink with no ink of the other side within \
         2 pt, over all ink, each page against its closest filed page; lower is closer). Whole document: {}.{part}",
        ink_pair(whole[0], whole[1])
    )
}

/// Where one `fb diff` stops: (gates passed, findings of the failing gate). A full pass is (5, 0).
fn reach(r: &Report) -> (usize, usize) {
    match r.pass {
        true => (GATES.len(), 0),
        false => (
            GATES.iter().position(|(g, _)| *g == r.gate).unwrap_or(0),
            r.findings.len(),
        ),
    }
}

fn describe(r: &Report) -> String {
    let (gate, n) = reach(r);
    let cap = if n >= crate::diff::LIST { "+" } else { "" };
    match GATES.get(gate) {
        None => "passes all five gates".to_string(),
        Some((g, name)) => {
            let first: String = r
                .findings
                .first()
                .map_or(String::new(), |s| s.chars().take(140).collect());
            match first.trim().is_empty() {
                true => format!("fails {g} {name} ({n}{cap} findings)"),
                false => format!(
                    "fails {g} {name} ({n}{cap} findings; first: `{}`)",
                    first.trim().replace('`', "'")
                ),
            }
        }
    }
}

/// The comment line comparing BEFORE and AFTER with the FILED-EXAMPLE: the gate each reaches and its finding
/// count, and which way the PR moved. Not a score (EVAL-LOOP R2): a later gate, or fewer findings at the same
/// gate, is closer; both capped at the listing limit reads as no measured change.
fn distance_line(before: Option<&Report>, after: Option<&Report>) -> String {
    let side = |r: Option<&Report>| r.map_or("not measured".to_string(), describe);
    let verdict = match (before.map(reach), after.map(reach)) {
        (Some(b), Some(a)) if a.0 != b.0 => match a.0 > b.0 {
            true => "closer to the filed example (passes a later gate)",
            false => "further from the filed example (fails an earlier gate)",
        },
        (Some(b), Some(a)) if a.1 < b.1 => {
            "closer to the filed example (fewer findings at the same gate)"
        }
        (Some(b), Some(a)) if a.1 > b.1 && b.1 < crate::diff::LIST => {
            "further from the filed example (more findings at the same gate)"
        }
        (Some(_), Some(_)) => "no measured change in distance",
        _ => "no comparison",
    };
    format!(
        "Distance from the filed example (`fb diff`, each page against the filed page with the closest text; staged gates, no score): BEFORE {}; AFTER {}. **{verdict}.**",
        side(before),
        side(after)
    )
}

fn geometry(img: &Path) -> Res<String> {
    let o = capture(
        Command::new("magick")
            .args(["identify", "-format", "%wx%h"])
            .arg(img),
    )?;
    Ok(String::from_utf8_lossy(&o.stdout).into_owned())
}

fn same_file(a: &Path, b: &Path) -> bool {
    matches!((std::fs::read(a), std::fs::read(b)), (Ok(x), Ok(y)) if x == y)
}

/// One manifest row: doc, id, page, status (`changed`, `new`, `deleted`, `unchanged`), png relative to out.
struct Row {
    doc: String,
    id: String,
    page: usize,
    status: &'static str,
    png: String,
    /// The `fb diff` line for this OUTPUT (empty without a FILED-EXAMPLE or a visual change).
    distance: String,
}

/// The rows for one OUTPUT: its changed pages (at most `limit`), or one `unchanged` row.
fn preview_one(
    root: &Path,
    o: &Opts,
    mb: &str,
    doc: &str,
    id: &str,
    out: &Path,
    font: &Path,
) -> Res<Vec<Row>> {
    let tmp = TempDir::new("preview")?;
    let t = tmp.path();
    let rel = format!("{doc}/usage/OUTPUT-{id}{}", suffix(&o.engine));
    let before = blob(root, mb, &rel, &t.join("before.pdf"))?;
    let after = blob(root, &o.head, &rel, &t.join("after.pdf"))?;
    let filed = blob(
        root,
        &o.head,
        &format!("{doc}/usage/FILED-EXAMPLE-{id}.pdf"),
        &t.join(format!("FILED-EXAMPLE-{id}.pdf")),
    )?;
    // fb diff reads the exemplar's masks from MASKS.json beside it
    blob(
        root,
        &o.head,
        &format!("{doc}/usage/MASKS.json"),
        &t.join("MASKS.json"),
    )?;
    let pleading = pleading_lines(root, &o.head, doc);
    let diff_of = |p: &Option<PathBuf>| match (&filed, p) {
        (Some(f), Some(p)) => diff_paired(f, p, pleading),
        _ => None,
    };
    let pages = |p: &Option<PathBuf>| p.as_deref().map_or(0, pdf_pages) as usize;
    let (nb, na) = (pages(&before), pages(&after));
    let filed_words = filed.as_deref().map(all_words).transpose()?;
    let ink = |p: &Option<PathBuf>, tag: &str| match (&filed, p, &filed_words) {
        (Some(f), Some(p), Some(fw)) => ink_counts(p, f, fw, t, tag),
        _ => None,
    };
    let (ib, ia) = (ink(&before, "b"), ink(&after, "a"));
    // a page changed when its two ink rasters differ (or it exists on one side only)
    let moved = |p: usize| {
        !same_file(
            &t.join(format!("ink-b-{}.png", p - 1)),
            &t.join(format!("ink-a-{}.png", p - 1)),
        )
    };
    let touched: Vec<usize> = ib
        .iter()
        .chain(&ia)
        .flatten()
        .map(|(p, _, _)| *p)
        .filter(|p| moved(*p))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let all = |_: usize| true;
    let only = |p: usize| touched.contains(&p);
    let distance = match &filed {
        Some(_) => format!(
            "{}\n\n{}",
            ink_line(
                [ink_sum(ib.as_ref(), &all), ink_sum(ia.as_ref(), &all)],
                [ink_sum(ib.as_ref(), &only), ink_sum(ia.as_ref(), &only)],
                &touched,
            ),
            distance_line(diff_of(&before).as_ref(), diff_of(&after).as_ref())
        ),
        None => String::new(),
    };
    let after_words = after.as_deref().map(all_words).transpose()?;
    let status = match (&before, &after) {
        (None, _) => "new",
        (_, None) => "deleted",
        _ => "changed",
    };
    let dir = out.join(doc);
    std::fs::create_dir_all(&dir)
        .map_err(|e| fail(2, format!("fb preview: {}: {e}", dir.display())))?;
    let mut rows = vec![];
    for page in 1..=nb.max(na) {
        if rows.len() == o.pages {
            break;
        }
        let shot = |pdf: &Option<PathBuf>, n: usize, name: &str| -> Res<Option<PathBuf>> {
            match pdf {
                Some(p) if page <= n => {
                    raster(p, page, &t.join(format!("{name}-{page}"))).map(Some)
                }
                _ => Ok(None),
            }
        };
        let (b, a) = (shot(&before, nb, "b")?, shot(&after, na, "a")?);
        if let (Some(x), Some(y)) = (&b, &a) {
            if same_file(x, y) {
                continue;
            }
        }
        let geo = geometry(
            a.as_deref()
                .or(b.as_deref())
                .expect("a page exists on one side"),
        )?;
        let filed_page = match (&filed_words, &after_words) {
            (Some(fw), Some(aw)) => aw.get(page - 1).map_or(0, |w| best_page(w, fw).1),
            (Some(fw), None) => page.min(fw.len()),
            _ => 0,
        };
        let f = match (&filed, filed_page) {
            (Some(p), n) if n > 0 => Some(raster(p, n, &t.join(format!("f-{page}")))?),
            _ => None,
        };
        let d = diff_tile(b.as_deref(), a.as_deref(), &geo, t)?;
        let nf = filed_words.as_ref().map_or(0, Vec::len);
        let [cb, ca, cd, cf] = captions(page, nb, na, filed_page, nf);
        let caps = [
            (b.as_deref(), cb),
            (a.as_deref(), ca),
            (Some(d.as_path()), cd),
            (f.as_deref(), cf),
        ];
        let tiles: Vec<PathBuf> = caps
            .iter()
            .enumerate()
            .map(|(k, (img, cap))| {
                let dst = t.join(format!("tile-{page}-{k}.png"));
                tile(*img, &geo, cap, font, &dst).map(|_| dst)
            })
            .collect::<Res<_>>()?;
        let png = format!("{doc}/PREVIEW-{id}-p{page}.png");
        run(
            Command::new("magick")
                .args(["-background", "white", "-gravity", "north", "("])
                .args(&tiles[..2])
                .args(["-bordercolor", "white", "-border", "6", "+append", ")", "("])
                .args(&tiles[2..])
                .args([
                    "-bordercolor",
                    "white",
                    "-border",
                    "6",
                    "+append",
                    ")",
                    "-append",
                ])
                .args(["-bordercolor", "white", "-border", "6"])
                .arg(out.join(&png)),
            "magick",
        )?;
        rows.push(Row {
            doc: doc.into(),
            id: id.into(),
            page,
            status,
            png,
            distance: distance.clone(),
        });
    }
    Ok(match rows.is_empty() {
        true => vec![Row {
            doc: doc.into(),
            id: id.into(),
            page: 0,
            status: "unchanged",
            png: String::new(),
            distance: String::new(),
        }],
        false => rows,
    })
}

/// Doc folders whose template sources (`<doc>/typst|latex|docx/...`) the diff touches.
pub(crate) fn template_docs(changed: &str) -> BTreeSet<String> {
    changed
        .lines()
        .filter(|p| p.starts_with("courts/"))
        .filter_map(|p| {
            ["/typst/", "/latex/", "/docx/"]
                .iter()
                .find_map(|e| p.find(e).map(|i| p[..i].to_string()))
        })
        .collect()
}

/// The court a doc folder belongs to, by the longest `path` prefix in data/index.json, else the folder itself.
pub(crate) fn court_of(index: &Value, doc: &str) -> String {
    index["courts"]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(_, c)| Some((c["path"].as_str()?, c["name"].as_str()?)))
        .filter(|(p, _)| doc == *p || doc.starts_with(&format!("{p}/")))
        .max_by_key(|(p, _)| p.len())
        .map_or_else(|| doc.to_string(), |(_, n)| n.to_string())
}

/// `### <court> · <doc type> · sample <id>` and the folder path, for one OUTPUT (or a template-only folder).
fn heading(r: &Row, court: &str) -> String {
    let kind = r.doc.rsplit('/').next().unwrap_or(&r.doc);
    let what = match (r.id.as_str(), r.status) {
        ("", _) => "template files changed".to_string(),
        (id, "new") => format!("sample `{id}`, new"),
        (id, "deleted") => format!("sample `{id}`, deleted"),
        (id, _) => format!("sample `{id}`"),
    };
    format!("\n### {court} · {kind} · {what}\n\n`{}`\n\n", r.doc)
}

/// The distance paragraph under an OUTPUT's heading, if any.
fn dist(r: &Row) -> String {
    match r.distance.is_empty() {
        true => String::new(),
        false => format!("{}\n\n", r.distance),
    }
}

/// The PR comment for `rows`, grouped by OUTPUT, images linked under `prefix`.
fn comment(
    rows: &[Row],
    engine: &str,
    prefix: &str,
    revs: (&str, &str),
    court: &dyn Fn(&str) -> String,
) -> String {
    let head = format!(
        "{MARKER}\n## Template previews ({engine})\n\nBEFORE = `{}` (base), AFTER = `{}` (this PR's latest commit; this \
         comment is replaced on every push). Each image: top row BEFORE | AFTER, bottom row CHANGES (red = removed by \
         this PR, green = added, black = same) | the REAL FILED EXAMPLE page with the closest text. Unchanged pages are \
         omitted.\n",
        revs.0, revs.1
    );
    let body: String = rows
        .iter()
        .fold((String::new(), String::new()), |(acc, last), r| {
            let key = format!("{}\t{}", r.doc, r.id);
            let title = (key != last)
                .then(|| heading(r, &court(&r.doc)) + &dist(r))
                .unwrap_or_default();
            let line = match (r.id.as_str(), r.status) {
                ("", _) => "Every rendered OUTPUT is byte-identical to BEFORE: no visual change.\n"
                    .to_string(),
                (_, "unchanged") => "No visual change.\n".to_string(),
                _ => format!("![page {}]({prefix}/{})\n", r.page, r.png),
            };
            (acc + &title + &line, key)
        })
        .0;
    match rows.is_empty() {
        true => head + "\nNo template or committed OUTPUT pdf changed.\n",
        false => head + &body,
    }
}

pub fn main(args: &[String]) -> Res<ExitCode> {
    let o = opts(args)?;
    let root = repo_root()?;
    let out = o
        .out
        .clone()
        .unwrap_or_else(|| root.join(".overlay/preview"));
    let font = root.join("fonts/eb-garamond/EBGaramond-Regular.otf");
    let mb = String::from_utf8_lossy(&git(&root, &["merge-base", &o.base, &o.head])?)
        .trim()
        .to_string();
    let changed =
        String::from_utf8_lossy(&git(&root, &["diff", "--name-only", &mb, &o.head])?).into_owned();
    let outputs: Vec<(String, String)> = changed
        .lines()
        .filter_map(|p| output_of(p, &o.engine))
        .collect();
    if out.exists() {
        std::fs::remove_dir_all(&out)
            .map_err(|e| fail(2, format!("fb preview: {}: {e}", out.display())))?;
    }
    std::fs::create_dir_all(&out)
        .map_err(|e| fail(2, format!("fb preview: {}: {e}", out.display())))?;
    let with_output: BTreeSet<&str> = outputs.iter().map(|(d, _)| d.as_str()).collect();
    let rows: Vec<Row> = outputs
        .iter()
        .map(|(doc, id)| preview_one(&root, &o, &mb, doc, id, &out, &font))
        .collect::<Res<Vec<_>>>()?
        .into_iter()
        .flatten()
        .chain(
            template_docs(&changed)
                .into_iter()
                .filter(|d| !with_output.contains(d.as_str()))
                .map(|doc| Row {
                    doc,
                    id: String::new(),
                    page: 0,
                    status: "unchanged",
                    png: String::new(),
                    distance: String::new(),
                }),
        )
        .collect();
    let index: Value = git(&root, &["show", &format!("{}:data/index.json", o.head)])
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or(Value::Null);
    let short = |r: &str| {
        git(&root, &["rev-parse", "--short=10", r])
            .map(|b| String::from_utf8_lossy(&b).trim().to_string())
            .unwrap_or_else(|_| r.to_string())
    };
    let revs = (short(&mb), short(&o.head));
    let tsv: String = rows
        .iter()
        .map(|r| format!("{}\t{}\t{}\t{}\t{}\n", r.doc, r.id, r.page, r.status, r.png))
        .collect();
    let write = |name: &str, s: &str| {
        std::fs::write(out.join(name), s).map_err(|e| fail(2, format!("fb preview: {name}: {e}")))
    };
    write("manifest.tsv", &tsv)?;
    write(
        "comment.md",
        &comment(
            &rows,
            &o.engine,
            &o.prefix,
            (&revs.0, &revs.1),
            &|d: &str| court_of(&index, d),
        ),
    )?;
    println!(
        "fb preview: {} OUTPUT pdf(s), {} image(s) in {}",
        outputs.len(),
        rows.iter().filter(|r| !r.png.is_empty()).count(),
        out.display()
    );
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_paths_are_matched_by_engine() {
        let p = "courts/dc-circuit/court-of-appeals/answering-brief/usage/OUTPUT-answering-brief-2.typst.pdf";
        assert_eq!(
            output_of(p, "typst"),
            Some((
                "courts/dc-circuit/court-of-appeals/answering-brief".into(),
                "answering-brief-2".into()
            ))
        );
        assert_eq!(output_of(p, "latex"), None);
        let d = "courts/x/usage/OUTPUT-complaint.docx.pdf";
        assert_eq!(
            output_of(d, "docx"),
            Some(("courts/x".into(), "complaint".into()))
        );
        assert_eq!(
            output_of("courts/x/usage/OUTPUT-complaint.docx", "docx"),
            None
        );
        assert_eq!(
            output_of("courts/x/usage/FILED-EXAMPLE-complaint.pdf", "typst"),
            None
        );
        assert_eq!(
            output_of("docs/usage/OUTPUT-complaint.typst.pdf", "typst"),
            None
        );
    }

    #[test]
    fn comment_groups_rows_and_links_under_prefix() {
        let rows = vec![
            Row {
                doc: "courts/a".into(),
                id: "complaint".into(),
                page: 1,
                status: "changed",
                png: "courts/a/PREVIEW-complaint-p1.png".into(),
                distance: "D".into(),
            },
            Row {
                doc: "courts/a".into(),
                id: "complaint".into(),
                page: 3,
                status: "changed",
                png: "courts/a/PREVIEW-complaint-p3.png".into(),
                distance: "D".into(),
            },
            Row {
                doc: "courts/b".into(),
                id: "answer".into(),
                page: 0,
                status: "unchanged",
                png: String::new(),
                distance: String::new(),
            },
        ];
        let court = |d: &str| format!("Court {}", &d[7..]);
        let c = comment(&rows, "typst", "https://x/y", ("aaa", "bbb"), &court);
        assert!(c.starts_with(MARKER));
        assert!(c.contains("BEFORE = `aaa` (base), AFTER = `bbb`"));
        assert_eq!(
            c.matches("### Court a · a · sample `complaint`\n\n`courts/a`")
                .count(),
            1
        );
        assert!(c.contains("`courts/a`\n\nD\n\n![page 1]"));
        assert!(c.contains("![page 3](https://x/y/courts/a/PREVIEW-complaint-p3.png)"));
        assert!(c.contains("### Court b · b · sample `answer`\n\n`courts/b`\n\nNo visual change."));
        let t = Row {
            doc: "courts/c/motion-brief".into(),
            id: String::new(),
            page: 0,
            status: "unchanged",
            png: String::new(),
            distance: String::new(),
        };
        assert!(comment(&[t], "typst", ".", ("a", "b"), &court)
            .contains("· motion-brief · template files changed"));
        assert!(comment(&[], "typst", ".", ("a", "b"), &court)
            .contains("No template or committed OUTPUT pdf changed."));
    }

    #[test]
    fn distance_names_the_gate_and_the_direction() {
        let r = |pass: bool, gate: &'static str, n: usize| Report {
            pass,
            gate,
            findings: vec![String::new(); n],
        };
        let l = distance_line(Some(&r(false, "G2", 4)), Some(&r(false, "G3", 9)));
        assert!(l.contains("BEFORE fails G2 content and order (4 findings); AFTER fails G3 line breaks and line positions (9 findings)."));
        assert!(l.contains("**closer to the filed example (passes a later gate).**"));
        assert!(
            distance_line(Some(&r(false, "G3", 9)), Some(&r(false, "G1", 1)))
                .contains("further from the filed example (fails an earlier gate)")
        );
        assert!(
            distance_line(Some(&r(false, "G3", 9)), Some(&r(false, "G3", 2)))
                .contains("closer to the filed example (fewer findings")
        );
        assert!(
            distance_line(Some(&r(false, "G3", 2)), Some(&r(false, "G3", 9)))
                .contains("further from the filed example (more findings")
        );
        let cap = crate::diff::LIST;
        let l = distance_line(Some(&r(false, "G3", cap)), Some(&r(false, "G3", cap)));
        assert!(l.contains(&format!("({cap}+ findings)")) && l.contains("no measured change"));
        assert!(
            distance_line(Some(&r(false, "G4", 1)), Some(&r(true, "G4", 0)))
                .contains("AFTER passes all five gates")
        );
        let one = Report {
            pass: false,
            gate: "G1",
            findings: vec!["p.1 left `x` +3.2 pt".into()],
        };
        assert!(describe(&one).ends_with("(1 findings; first: `p.1 left 'x' +3.2 pt`)"));
        assert!(distance_line(None, Some(&r(true, "G4", 0))).contains("BEFORE not measured"));
    }

    #[test]
    fn ink_line_states_both_sides_and_the_change() {
        let l = ink_pair(Some((40.0, 100.0)), Some((30.0, 100.0)));
        assert_eq!(
            l,
            "BEFORE 40.0%; AFTER 30.0%; this PR: **-10.0 points (closer)**"
        );
        assert!(
            ink_pair(Some((30.0, 100.0)), Some((45.0, 100.0))).contains("+15.0 points (further)")
        );
        assert!(ink_pair(Some((30.0, 100.0)), Some((30.01, 100.0)))
            .contains("**0.0 points (no change)**"));
        assert!(ink_pair(None, Some((1.0, 4.0)))
            .contains("BEFORE not measured; AFTER 25.0%; this PR: **no comparison**"));
        let w = [Some((40.0, 100.0)), Some((39.0, 100.0))];
        let c = [Some((8.0, 10.0)), Some((2.0, 10.0))];
        let l = ink_line(w, c, &[1, 3]);
        assert!(l.contains("gates nothing"));
        assert!(l.contains(
            "Whole document: BEFORE 40.0%; AFTER 39.0%; this PR: **-1.0 points (closer)**."
        ));
        assert!(l.ends_with("Pages this PR changed (p. 1, 3): BEFORE 80.0%; AFTER 20.0%; this PR: **-60.0 points (closer)**."));
        assert!(!ink_line(w, c, &[]).contains("Pages this PR changed"));
        let pages = vec![(1, 1.0, 10.0), (2, 3.0, 10.0)];
        assert_eq!(ink_sum(Some(&pages), &|p| p == 2), Some((3.0, 10.0)));
        assert_eq!(ink_sum(Some(&pages), &|_| false), None);
    }

    #[test]
    fn captions_name_each_tile() {
        let c = captions(2, 3, 1, 7, 31);
        assert_eq!(c[0], "BEFORE THIS PR: page 2 of 3");
        assert_eq!(c[1], "AFTER THIS PR: no page 2");
        assert!(c[2].starts_with("CHANGES: red = removed, green = added"));
        assert_eq!(c[3], "REAL FILED EXAMPLE: page 7 of 31 (closest text)");
        assert_eq!(
            captions(1, 1, 1, 0, 0)[3],
            "REAL FILED EXAMPLE: none for this sample"
        );
    }

    #[test]
    fn template_docs_are_the_folders_above_an_engine_dir() {
        let ch = "courts/x/motion-brief/typst/a.typ\ncourts/x/motion-brief/docx/r.xml\ncourts/y/usage/INPUT-a.md\nlib/typst/x.typ\n";
        assert_eq!(
            template_docs(ch).into_iter().collect::<Vec<_>>(),
            vec!["courts/x/motion-brief".to_string()]
        );
    }

    #[test]
    fn court_is_the_longest_index_path_prefix() {
        let ix: Value = serde_json::json!({"courts": {"a": {"path": "courts/x", "name": "X"}, "b": {"path": "courts/x/y", "name": "Y"}}});
        assert_eq!(court_of(&ix, "courts/x/y/motion-brief"), "Y");
        assert_eq!(court_of(&ix, "courts/x/yz"), "X");
        assert_eq!(court_of(&ix, "courts/q"), "courts/q");
    }
}
