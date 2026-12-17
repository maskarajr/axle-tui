#!/usr/bin/env python3
"""One changelog entry per merged PR (first-parent) since the previous tag."""
from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys
import urllib.error
import urllib.request
from datetime import datetime, timezone
from typing import Optional

CONV = re.compile(
    r"^(?P<type>feat|fix|docs?|style|refactor|perf|test|build|ci|chore|revert)"
    r"(?:\((?P<scope>[^)]+)\))?(?P<breaking>!)?:\s*(?P<title>.+)$",
    re.I,
)
MERGE_PR = re.compile(r"^Merge pull request #(\d+)\b")
TRAILING_PR = re.compile(r"\(#(\d+)\)\s*$")
SEMVER = re.compile(r"^v?(\d+)\.(\d+)\.(\d+)$")
SAFE_REF = re.compile(r"^[A-Za-z0-9._/\-]+$")

GROUPS = [
    "Features",
    "Bug Fixes",
    "Performance",
    "Refactor",
    "Docs",
    "CI/Build",
    "Testing",
    "Styling",
    "Security",
    "Dependencies",
    "Miscellaneous",
    "Revert",
]

TYPE_GROUP = {
    "feat": "Features",
    "fix": "Bug Fixes",
    "perf": "Performance",
    "refactor": "Refactor",
    "doc": "Docs",
    "docs": "Docs",
    "ci": "CI/Build",
    "build": "CI/Build",
    "test": "Testing",
    "style": "Styling",
    "revert": "Revert",
    "chore": "Miscellaneous",
}


def die(msg: str, code: int = 1) -> None:
    sys.stderr.write(msg + "\n")
    raise SystemExit(code)


def run_git(*args: str) -> str:
    r = subprocess.run(
        ["git", *args],
        check=False,
        capture_output=True,
        text=True,
    )
    if r.returncode != 0:
        die(f"error: git {' '.join(args)} failed: {r.stderr.strip()}")
    return r.stdout


def repo_slug() -> str:
    slug = os.environ.get("GITHUB_REPOSITORY", "maskarajr/axle-tui")
    if not re.fullmatch(r"[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+", slug):
        die(f"error: invalid GITHUB_REPOSITORY: {slug}")
    return slug


def token() -> str:
    return os.environ.get("GITHUB_TOKEN") or os.environ.get("GH_TOKEN") or ""


def gh_json(path: str) -> Optional[dict]:
    tok = token()
    url = f"https://api.github.com{path}"
    req = urllib.request.Request(
        url,
        headers={
            "Accept": "application/vnd.github+json",
            "User-Agent": "axle-tui-release-notes",
            "X-GitHub-Api-Version": "2022-11-28",
            **({"Authorization": f"Bearer {tok}"} if tok else {}),
        },
    )
    try:
        with urllib.request.urlopen(req, timeout=30) as resp:
            return json.load(resp)
    except urllib.error.HTTPError as e:
        if e.code == 404:
            return None
        body = e.read().decode("utf-8", "replace")
        die(f"error: GitHub API {e.code} for {path}: {body[:300]}")
    except urllib.error.URLError as e:
        die(f"error: GitHub API request failed: {e}")
    return None


def previous_tag(head: str) -> str:
    tags = [
        t
        for t in run_git("tag", "--list", "v[0-9]*.[0-9]*.[0-9]*", "--sort=-v:refname").splitlines()
        if t
    ]
    for tag in tags:
        r = subprocess.run(
            ["git", "merge-base", "--is-ancestor", tag, head],
            check=False,
            capture_output=True,
        )
        if r.returncode == 0:
            return tag
    die("error: no previous vX.Y.Z tag is an ancestor of HEAD")
    raise AssertionError


def parse_pr_number(subject: str) -> Optional[int]:
    m = MERGE_PR.match(subject)
    if m:
        return int(m.group(1))
    m = TRAILING_PR.search(subject)
    if m:
        return int(m.group(1))
    return None


def strip_conv(text: str) -> tuple[str, str, bool]:
    """Return (group, display_title, is_feat_or_breaking_feat)."""
    raw = text.strip()
    m = CONV.match(raw)
    if not m:
        return "Miscellaneous", raw, False
    typ = m.group("type").lower()
    scope = (m.group("scope") or "").lower()
    breaking = bool(m.group("breaking"))
    title = m.group("title").strip()
    title = TRAILING_PR.sub("", title).strip()
    if typ == "chore" and "release" in scope:
        return "SKIP", title, False
    if typ == "chore" and (
        "deps" in scope or "dependabot" in scope or scope == "dependencies"
    ):
        return "Dependencies", title, False
    group = TYPE_GROUP.get(typ, "Miscellaneous")
    feat = typ == "feat" or breaking
    return group, title, feat or breaking


def is_dependabot(author: str, title: str) -> bool:
    a = author.lower()
    t = title.lower()
    return (
        a in {"dependabot", "dependabot[bot]"}
        or "dependabot" in a
        or t.startswith("chore(deps")
        or "/dependabot/" in t
    )


def cargo_version() -> str:
    meta = subprocess.run(
        ["cargo", "metadata", "--no-deps", "--format-version", "1"],
        check=False,
        capture_output=True,
        text=True,
    )
    if meta.returncode != 0:
        die(f"error: cargo metadata failed: {meta.stderr.strip()}")
    data = json.loads(meta.stdout)
    pkgs = [p for p in data["packages"] if p["name"] == "axle-tui"]
    if len(pkgs) != 1:
        die("error: expected exactly one package named axle-tui")
    return pkgs[0]["version"]


def bump_version(current: str, entries: list[dict]) -> str:
    m = SEMVER.match(current)
    if not m:
        die(f"error: current version is not X.Y.Z: {current}")
    major, minor, patch = (int(x) for x in m.groups())
    kinds = []
    for e in entries:
        if e["group"] == "SKIP":
            continue
        raw = e.get("raw_title") or e["title"]
        cm = CONV.match(raw.strip())
        breaking = bool(cm and cm.group("breaking")) or e.get("breaking")
        typ = cm.group("type").lower() if cm else ""
        if breaking:
            kinds.append("breaking")
        elif typ == "feat" or e["group"] == "Features":
            kinds.append("feat")
        else:
            kinds.append("other")
    if major == 0:
        if "breaking" in kinds or "feat" in kinds:
            return f"{major}.{minor + 1}.0"
        return f"{major}.{minor}.{patch + 1}"
    if "breaking" in kinds:
        return f"{major + 1}.0.0"
    if "feat" in kinds:
        return f"{major}.{minor + 1}.0"
    return f"{major}.{minor}.{patch + 1}"


def fetch_pr(n: int) -> Optional[dict]:
    slug = repo_slug()
    data = gh_json(f"/repos/{slug}/pulls/{n}")
    if not data:
        return None
    user = data.get("user") or {}
    return {
        "number": n,
        "title": (data.get("title") or "").strip(),
        "author": (user.get("login") or "").strip(),
        "body": data.get("body") or "",
    }


def collect_entries(head: str) -> list[dict]:
    if not SAFE_REF.fullmatch(head) or ".." in head or head.startswith("-"):
        die(f"error: invalid git ref: {head}")
    prev = previous_tag(head)
    log = run_git(
        "log",
        "--first-parent",
        "--reverse",
        "--format=%H%x00%s",
        f"{prev}..{head}",
    )
    entries: list[dict] = []
    seen_pr: set[int] = set()
    for line in log.splitlines():
        if not line:
            continue
        sha, subject = line.split("\x00", 1)
        pr_n = parse_pr_number(subject)
        if pr_n is not None:
            if pr_n in seen_pr:
                continue
            seen_pr.add(pr_n)
            pr = fetch_pr(pr_n)
            if pr:
                raw = pr["title"]
                author = pr["author"]
                group, title, _ = strip_conv(raw)
                cm = CONV.match(raw)
                breaking = bool(cm and cm.group("breaking")) or (
                    "BREAKING CHANGE" in (pr.get("body") or "")
                )
                if group == "SKIP":
                    continue
                if is_dependabot(author, raw):
                    group = "Dependencies"
                    _, title, _ = strip_conv(raw)
                entries.append(
                    {
                        "group": group,
                        "title": title,
                        "raw_title": raw,
                        "number": pr_n,
                        "author": author,
                        "breaking": breaking,
                    }
                )
                continue
        group, title, _ = strip_conv(subject)
        if group == "SKIP":
            continue
        entries.append(
            {
                "group": group,
                "title": title,
                "raw_title": subject,
                "number": None,
                "author": "",
                "breaking": bool(CONV.match(subject) and CONV.match(subject).group("breaking")),
                "sha": sha,
            }
        )

    preview_n = os.environ.get("PREVIEW_PR_NUMBER", "").strip()
    if preview_n.isdigit():
        n = int(preview_n)
        if n not in seen_pr:
            title_env = os.environ.get("PREVIEW_PR_TITLE", "").strip()
            author_env = os.environ.get("PREVIEW_PR_AUTHOR", "").strip()
            pr = fetch_pr(n) if token() else None
            raw = (pr["title"] if pr else title_env) or title_env
            author = (pr["author"] if pr else author_env) or author_env
            if raw:
                group, title, _ = strip_conv(raw)
                if group != "SKIP":
                    if is_dependabot(author, raw):
                        group = "Dependencies"
                        _, title, _ = strip_conv(raw)
                    entries.append(
                        {
                            "group": group,
                            "title": title,
                            "raw_title": raw,
                            "number": n,
                            "author": author,
                            "breaking": False,
                        }
                    )
    return entries


def render_section(version: str, entries: list[dict], day: Optional[str] = None) -> str:
    ver = version.lstrip("v")
    if not SEMVER.match(ver):
        die(f"error: invalid version: {version}")
    date = day or datetime.now(timezone.utc).date().isoformat()
    slug = repo_slug()
    lines = [f"## [{ver}] - {date}", ""]
    by_group: dict[str, list[dict]] = {g: [] for g in GROUPS}
    extra: dict[str, list[dict]] = {}
    for e in entries:
        if e["group"] == "SKIP":
            continue
        if e["group"] in by_group:
            by_group[e["group"]].append(e)
        else:
            extra.setdefault(e["group"], []).append(e)
    for group in GROUPS + list(extra):
        bucket = by_group.get(group) or extra.get(group) or []
        if not bucket:
            continue
        lines.append(f"### {group}")
        lines.append("")
        for e in bucket:
            item = e["title"]
            if e.get("breaking"):
                item = "[**breaking**] " + item
            if e.get("number"):
                item += f" ([#{e['number']}](https://github.com/{slug}/pull/{e['number']}))"
            if e.get("author"):
                item += f" by @{e['author']}"
            lines.append(f"- {item}")
        lines.append("")
    return "\n".join(lines).rstrip() + "\n"


def main() -> None:
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--preview", action="store_true", help="print next section (no files)")
    p.add_argument("--bumped-version", action="store_true", help="print next X.Y.Z")
    p.add_argument("--section", metavar="X.Y.Z", help="render section for this version")
    p.add_argument("--head", default=os.environ.get("RELEASE_NOTES_HEAD", "HEAD"))
    args = p.parse_args()
    head = args.head
    entries = collect_entries(head)
    current = cargo_version() if os.path.exists("Cargo.toml") else "0.0.0"
    bumped = bump_version(current, entries)
    if args.bumped_version:
        print(bumped)
        return
    version = args.section or bumped
    text = render_section(version, entries)
    sys.stdout.write(text)


if __name__ == "__main__":
    main()
