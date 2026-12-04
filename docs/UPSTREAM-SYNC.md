# Upstream sync (fork-only)

This repository, CourtHand, is a fork of [davidawad/formbook](https://github.com/davidawad/formbook). Formbook supplies the court
templates, document types, rules and tooling; this fork adds the judge layer ([JUDGES.md](JUDGES.md)). The upstream
sync keeps pulling formbook's new courts, document types and rule updates into this fork's `master` without anyone
having to remember to.

## What it does

`.github/workflows/upstream-sync.yml` runs once a day (07:37 UTC) and on demand (Actions tab, "upstream-sync", "Run
workflow"). It checks out `master` with full history and runs `.github/scripts/upstream-sync.sh`, which:

1. fetches formbook's `master` into `refs/remotes/upstream/master`;
2. reports what upstream has that this fork does not: the number of new commits (and the newest 20), **new courts**
   (each added `court.json`: alias and name), **new document types** (each added `typst/main.typ`: court and doc
   type), the courts whose `rules.md` changed, and whether `tools/`, `lib/` or `.github/workflows/` changed;
3. merges it (`git merge --no-edit`). On a conflict it lists the conflicted files, aborts the merge and stops;
4. after a clean merge runs the gates, which test that the judge layer still works on upstream's latest code:
   - the `fb` build (`cargo build --release --manifest-path tools/fb/Cargo.toml`);
   - the judge layer's tests (`cargo test --release --manifest-path tools/fb/Cargo.toml judges`);
   - `fb judges check <alias>` for every court in `data/judge-sources.json`. Exit 0 or 1 passes (1 means the
     check found known conflicts between a judge's order and the court's layout, which it lists); anything else
     fails.

   If a gate fails, the merge is undone and the run stops. The gates do not test upstream's own generated files.
5. If the merge passed, the workflow pushes it to `master`.
6. After a pushed merge, it starts the Word template library (`word-templates.yml`, docs/WORD-TEMPLATES.md) on
   `master` with `gh workflow run`, and the summary says so. A push made with `GITHUB_TOKEN` starts no other workflow,
   so without this step the library would not be rebuilt after an automatic merge; a run started by hand
   (`workflow_dispatch`) with that token does start. The job has `actions: write` for this one call.

The report is printed in the log and written to the run's summary page, with the exact commands to finish the merge
by hand when it could not be done automatically. Any failure (a conflict, a failed gate, a refused push) fails the
run, so GitHub shows it as failed and, by default, notifies the person who last changed the workflow's schedule.
The workflow does not open issues (issues are disabled on this fork).

## One-time setup

1. **Enable Actions on the fork.** GitHub turns workflows off on new forks: on the repository's Actions tab, click
   "I understand my workflows, go ahead and enable them". Scheduled workflows run only from the default branch, so
   this file must be on `master`.
2. **Optional: a token for workflow changes.** The token GitHub gives every run (`GITHUB_TOKEN`) cannot push a
   commit that adds or changes a file under `.github/workflows/`. When upstream changes one of its workflows, the
   merge passes the gates but the push is refused, and the run's summary says so. To let those merges through,
   create a personal access token (classic, with the `repo` and `workflow` scopes; or fine-grained, with Contents
   and Workflows read and write on this repository) and store it under Settings, Secrets and variables, Actions, as
   `UPSTREAM_SYNC_TOKEN`. Without it, merge those updates by hand (below). A push made with that token also starts
   this repository's other workflows on `master`; a push made with `GITHUB_TOKEN` does not, which is why step 6 starts
   the library itself. With the token both may start it; its concurrency group keeps the newer run.

## Running it by hand

From a clean checkout of `master`:

```sh
just upstream-sync --check   # fetch and report only
just upstream-sync           # fetch, merge, run the gates; then: git push origin HEAD:master
just upstream-sync --gates   # only the gates, e.g. after resolving a conflict by hand
```

(`bash .github/scripts/upstream-sync.sh [--check | --gates]` without `just`.) `UPSTREAM_URL` and `UPSTREAM_BRANCH`
override the defaults (`https://github.com/davidawad/formbook.git`, `master`), for example to test against a local
copy.

After a conflict, the summary gives these steps:

```sh
git fetch https://github.com/davidawad/formbook.git master:refs/remotes/upstream/master
git merge refs/remotes/upstream/master            # resolve any conflicts, then commit
bash .github/scripts/upstream-sync.sh --gates
git push origin HEAD:master
```

## Exit codes

| Code | Meaning |
|------|---------|
| 0 | Up to date, or merged and every gate passed (`--gates`: every gate passed). |
| 10 | `--check` only: upstream has commits this branch does not. |
| 2 | The merge conflicted. It was aborted; the branch and working tree are as they were. |
| 3 | A gate failed after a clean merge. The merge was undone (`--gates`: a gate failed). |
| 1 | Anything else: the fetch failed, the working tree has uncommitted changes, an unknown argument. |

## The editing rule that keeps merges clean

Upstream merges conflict only where this fork and upstream change the same lines. So:

- **New fork-only files go in paths upstream will not create**: `tools/fb/src/judges/`, `courts/**/judges/`,
  `data/judge-sources.json`, `docs/JUDGES.md`, this file, `NOTICE.md`, `.github/scripts/upstream-sync.sh`,
  `.github/workflows/upstream-sync.yml`, `.github/workflows/judges-sync.yml`, `.github/scripts/judges-diff.py`.
- **In files upstream owns, insert; never rewrite an upstream line when an insertion will do**, and insert where
  upstream is unlikely to edit. Today the fork's footprint in upstream files is:
  - `tools/fb/src/main.rs`: `mod judges;` in its own commented group after upstream's module list (so rustfmt does
    not sort it into upstream's list), and the fork's match arms first (`judges`, and `build` when the build is the
    judge layer's). Upstream's usage string is not touched.
  - `tools/fb/src/filing.rs`: one modified line, `template_dir` made `pub(crate)` so the judge layer resolves a court
    folder exactly as `fb build` does. This is the one upstream line the fork changes; if upstream edits that
    signature, the merge will conflict there and the resolution is to keep upstream's line with `pub(crate)` added.
  - `justfile`: the `judges` and `upstream-sync` recipes, inserted after `build`.
  - `skills/formbook/SKILL.md`: inserted paragraphs about the judge step.
  - `README.md`: one short block at the very top, between `<!-- judges-fork:start -->` and `<!-- judges-fork:end -->`,
    pointing to `.github/README.md`. The fork's front page is `.github/README.md`, which GitHub shows instead of the root
    README and which upstream does not have, so it never conflicts.
- Check the footprint with `git diff upstream/master --stat` and per-file diffs before committing.
- Fix or add court templates upstream, in formbook; they arrive here through this sync.
