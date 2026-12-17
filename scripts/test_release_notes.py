#!/usr/bin/env python3
"""Range and grouping tests for release-notes.py (synthetic git repos)."""
from __future__ import annotations

import importlib.util
import os
import subprocess
import tempfile
import unittest
from datetime import datetime, timezone
from pathlib import Path

ROOT = Path(__file__).resolve().parent
SPEC = importlib.util.spec_from_file_location("release_notes", ROOT / "release-notes.py")
rn = importlib.util.module_from_spec(SPEC)
assert SPEC.loader is not None
SPEC.loader.exec_module(rn)


def git(repo: str, *args: str, date: str | None = None, env: dict | None = None) -> None:
    e = os.environ.copy()
    e["GIT_AUTHOR_NAME"] = "test"
    e["GIT_AUTHOR_EMAIL"] = "test@example.com"
    e["GIT_COMMITTER_NAME"] = "test"
    e["GIT_COMMITTER_EMAIL"] = "test@example.com"
    if date:
        e["GIT_AUTHOR_DATE"] = date
        e["GIT_COMMITTER_DATE"] = date
    if env:
        e.update(env)
    subprocess.check_call(["git", "-C", repo, *args], env=e, stdout=subprocess.DEVNULL)


def init_repo() -> str:
    tmp = tempfile.mkdtemp(prefix="axle-notes-")
    git(tmp, "init", "-b", "main")
    git(tmp, "config", "user.email", "test@example.com")
    git(tmp, "config", "user.name", "test")
    return tmp


def fake_prs(mapping: dict[int, dict]):
    def fetch(n: int):
        return mapping.get(n)

    return fetch


class GroupingTests(unittest.TestCase):
    def test_skip_chore_release(self) -> None:
        group, _, _ = rn.strip_conv("chore(release): v0.3.0")
        self.assertEqual(group, "SKIP")

    def test_feat_and_deps(self) -> None:
        g, t, feat = rn.strip_conv("feat(ui): add bar (#9)")
        self.assertEqual(g, "Features")
        self.assertEqual(t, "add bar")
        self.assertTrue(feat)
        g, _, _ = rn.strip_conv("chore(deps): bump foo")
        self.assertEqual(g, "Dependencies")
        self.assertTrue(rn.is_dependabot("dependabot[bot]", "chore(deps): bump foo"))

    def test_bump_0x_feat_is_minor(self) -> None:
        self.assertEqual(
            rn.bump_version(
                "0.2.0",
                [{"group": "Features", "title": "x", "raw_title": "feat: x"}],
            ),
            "0.3.0",
        )
        self.assertEqual(
            rn.bump_version(
                "0.2.0",
                [{"group": "Bug Fixes", "title": "x", "raw_title": "fix: x"}],
            ),
            "0.2.1",
        )

    def test_render_one_pr_line(self) -> None:
        text = rn.render_section(
            "0.3.0",
            [
                {
                    "group": "Features",
                    "title": "Install drivers",
                    "number": 2,
                    "author": "alice",
                    "breaking": False,
                }
            ],
            day="2026-12-17",
        )
        self.assertIn("## [0.3.0] - 2026-12-17", text)
        self.assertIn("### Features", text)
        self.assertIn("[#2]", text)
        self.assertIn("@alice", text)


class RangeTests(unittest.TestCase):
    def setUp(self) -> None:
        self._preview = os.environ.pop("PREVIEW_PR_NUMBER", None)

    def tearDown(self) -> None:
        if self._preview is not None:
            os.environ["PREVIEW_PR_NUMBER"] = self._preview

    def test_tag_on_first_parent_excludes_reachable_pr(self) -> None:
        repo = init_repo()
        git(repo, "commit", "--allow-empty", "-m", "feat: root (#1)", date="2026-01-01T00:00:00+00:00")
        git(repo, "tag", "-a", "v0.2.0", "-m", "v0.2.0")
        git(repo, "commit", "--allow-empty", "-m", "feat: later (#2)", date="2026-02-01T00:00:00+00:00")
        prs = fake_prs(
            {
                1: {
                    "title": "feat: root",
                    "author": "a",
                    "body": "",
                    "merged_at": "2026-01-01T00:00:00Z",
                },
                2: {
                    "title": "feat: later",
                    "author": "a",
                    "body": "",
                    "merged_at": "2026-02-01T00:00:00Z",
                },
            }
        )
        entries = rn.collect_entries("HEAD", cwd=repo, fetch_pr_fn=prs)
        nums = [e.get("number") for e in entries]
        self.assertEqual(nums, [2])
        self.assertEqual(rn.WARNINGS, [])

    def test_side_tag_date_fallback_excludes_earlier_pr(self) -> None:
        """Tag on a side line merged as second parent; PR before tag date is dropped."""
        repo = init_repo()
        git(repo, "commit", "--allow-empty", "-m", "base", date="2026-10-26T00:00:00+00:00")
        git(repo, "checkout", "-b", "release")
        git(
            repo,
            "commit",
            "--allow-empty",
            "-m",
            "chore(release): ship 0.2.0",
            date="2026-10-26T08:57:09+00:00",
        )
        git(repo, "tag", "-a", "v0.2.0", "-m", "v0.2.0")
        git(repo, "checkout", "main")
        git(
            repo,
            "commit",
            "--allow-empty",
            "-m",
            "feat: Install drivers through Windows Update COM (#1)",
            date="2026-10-26T08:52:13+00:00",
        )
        git(
            repo,
            "merge",
            "--no-ff",
            "--no-edit",
            "release",
            "-m",
            "chore(release): bring 0.2.0 onto main",
            date="2026-10-26T09:00:00+00:00",
        )
        git(
            repo,
            "commit",
            "--allow-empty",
            "-m",
            "feat: later work (#3)",
            date="2026-12-05T00:00:00+00:00",
        )
        self.assertTrue(rn.git_ok("merge-base", "--is-ancestor", "v0.2.0", "HEAD", cwd=repo))
        self.assertFalse(rn.tag_on_first_parent("v0.2.0", "HEAD", cwd=repo))
        prs = fake_prs(
            {
                1: {
                    "title": "Install drivers through Windows Update COM",
                    "author": "maskarajr",
                    "body": "",
                    "merged_at": "2026-10-26T08:52:13Z",
                },
                3: {
                    "title": "feat: later work",
                    "author": "maskarajr",
                    "body": "",
                    "merged_at": "2026-12-05T00:00:00Z",
                },
            }
        )
        entries = rn.collect_entries("HEAD", cwd=repo, fetch_pr_fn=prs)
        nums = [e.get("number") for e in entries]
        self.assertEqual(nums, [3])
        self.assertTrue(any("not on its first-parent" in w for w in rn.WARNINGS))

    def test_exclude_pr_reachable_from_tag(self) -> None:
        repo = init_repo()
        git(repo, "commit", "--allow-empty", "-m", "feat: old (#1)", date="2026-01-01T00:00:00+00:00")
        git(repo, "tag", "v0.1.0")
        git(repo, "commit", "--allow-empty", "-m", "feat: new (#2)", date="2026-03-01T00:00:00+00:00")
        git(repo, "tag", "v0.2.0")
        git(repo, "commit", "--allow-empty", "-m", "feat: after (#4)", date="2026-04-01T00:00:00+00:00")
        prs = fake_prs(
            {
                1: {"title": "feat: old", "author": "a", "body": "", "merged_at": "2026-01-01T00:00:00Z"},
                2: {"title": "feat: new", "author": "a", "body": "", "merged_at": "2026-03-01T00:00:00Z"},
                4: {"title": "feat: after", "author": "a", "body": "", "merged_at": "2026-04-01T00:00:00Z"},
            }
        )
        entries = rn.collect_entries("HEAD", cwd=repo, fetch_pr_fn=prs)
        self.assertEqual([e.get("number") for e in entries], [4])
        self.assertEqual(rn.previous_tag("HEAD", cwd=repo), "v0.2.0")

    def test_parse_iso_z(self) -> None:
        dt = rn.parse_iso("2026-10-26T08:52:13Z")
        self.assertEqual(dt, datetime(2026, 10, 26, 8, 52, 13, tzinfo=timezone.utc))


if __name__ == "__main__":
    unittest.main()
