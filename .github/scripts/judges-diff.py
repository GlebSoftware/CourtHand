#!/usr/bin/env python3
"""Fork-only (docs/JUDGES.md, "Weekly sync"): what a judge sync changed, per court, as markdown.

  python3 .github/scripts/judges-diff.py [REV]      compare REV (default HEAD) with the working tree

The profiles compared are the files courts/**/judges/*.yaml other than _court.yaml, tracked or new. A fact is the
same fact in both versions when its id, value and quote are the same. For each court (the profile's `judge.court`)
the report counts the profiles changed and new, the facts added and removed, and the facts that were
`verified: true` and are not any more; then it lists those facts, since each one is a sentence the court's document
no longer shows.

Needs git and PyYAML (python3-yaml). Exit 0 with the report on stdout; 2 when a profile does not parse.
"""
import json
import subprocess
import sys
from collections import defaultdict

import yaml

SPEC = ":(glob)courts/**/judges/*.yaml"
LISTED = 60  # facts that lost verification listed by name, at most


def git(*args, ok_fail=False):
    p = subprocess.run(["git", *args], capture_output=True, text=True, encoding="utf-8")
    if p.returncode != 0:
        if ok_fail:
            return None
        sys.exit(f"judges-diff: git {' '.join(args)}: {p.stderr.strip()}")
    return p.stdout


def changed_paths(rev):
    tracked = git("diff", "--name-only", "--no-renames", rev, "--", SPEC).splitlines()
    new = git("ls-files", "--others", "--exclude-standard", "--", SPEC).splitlines()
    return sorted({p for p in tracked + new if p and not p.rsplit("/", 1)[-1].startswith("_")})


def load(text, where):
    if text is None:
        return None
    try:
        return yaml.safe_load(text) or {}
    except yaml.YAMLError as e:
        print(f"judges-diff: {where} does not parse: {e}", file=sys.stderr)
        sys.exit(2)


def facts(profile):
    out = {}
    for f in (profile or {}).get("facts") or []:
        key = (str(f.get("id")), json.dumps(f.get("value"), sort_keys=True, default=str), str(f.get("quote")))
        out[key] = bool(f.get("verified"))
    return out


def main():
    rev = sys.argv[1] if len(sys.argv) > 1 else "HEAD"
    rows = defaultdict(lambda: {"changed": 0, "new": 0, "added": 0, "removed": 0, "lost": 0})
    lost = []
    for path in changed_paths(rev):
        old = load(git("show", f"{rev}:{path}", ok_fail=True), f"{rev}:{path}")
        try:
            with open(path, encoding="utf-8") as fh:
                new = load(fh.read(), path)
        except FileNotFoundError:
            new = None
        judge = ((new or old or {}).get("judge") or {})
        court = judge.get("court") or path.split("/judges/")[0]
        slug = judge.get("slug") or path.rsplit("/", 1)[-1].removesuffix(".yaml")
        r = rows[court]
        if old is None:
            r["new"] += 1
        else:
            r["changed"] += 1
        before, after = facts(old), facts(new)
        r["added"] += sum(1 for k in after if k not in before)
        r["removed"] += sum(1 for k in before if k not in after)
        for k, was in before.items():
            if was and k in after and not after[k]:
                r["lost"] += 1
                lost.append((court, slug, k[0], k[2]))

    if not rows:
        print("No judge profile changed.")
        return
    print("| Court | Profiles changed | New profiles | Facts added | Facts removed | Lost `verified: true` |")
    print("|---|---:|---:|---:|---:|---:|")
    total = defaultdict(int)
    for court in sorted(rows):
        r = rows[court]
        print(f"| {court} | {r['changed']} | {r['new']} | {r['added']} | {r['removed']} | {r['lost']} |")
        for k, v in r.items():
            total[k] += v
    print(
        f"| **all** | {total['changed']} | {total['new']} | {total['added']} | {total['removed']} | {total['lost']} |"
    )
    if lost:
        print()
        print("Facts that were `verified: true` and are not now (read each in the judge's order before merging):")
        print()
        for court, slug, fid, quote in lost[:LISTED]:
            q = " ".join(quote.split())
            q = q if len(q) <= 160 else q[:157] + "..."
            print(f"- {court} `{slug}` `{fid}`: {q}")
        if len(lost) > LISTED:
            print(f"- ... and {len(lost) - LISTED} more (`fb judges show <alias> <slug>`).")


if __name__ == "__main__":
    main()
