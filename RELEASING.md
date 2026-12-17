# Releasing

Three steps. Do not push a tag until the release PR is merged.

1. On `main`, run **Prepare release** (`prepare-release.yml`) in Actions.
   Leave `version` empty to bump from merged PR types, or pass `X.Y.Z`.
   That opens (or updates) `chore(release): vX.Y.Z` with Cargo.toml,
   Cargo.lock, and a dated CHANGELOG section.
2. Merge that PR.
3. Push an annotated tag on the merge commit:

   `git tag -a vX.Y.Z -m vX.Y.Z && git push origin vX.Y.Z`

   Tag-triggered `release.yml` builds `axle-vX.Y.Z-x86_64-windows.zip` (+
   `.sha256`) and a GitHub release whose notes are the CHANGELOG section.
   `publish.yml` publishes to crates.io via OIDC. Keep that filename; crates.io
   trusted publishing is bound to `publish.yml`.

`prepare-release.yml` only exists on `main` after this workflow file lands.
Dispatch it from `main`.

## Bump rules (0.y.z)

From merged PR titles (`scripts/release-notes.py`): `feat` always bumps
minor; breaking does **not** bump major while the version is 0.y.z.

- `feat` → minor
- breaking → minor (does not jump to 1.0.0)
- otherwise (`fix`, …) → patch

Override with the workflow `version` input (`1.2.3`, no `v`).

## Changelog source

Feature PRs do **not** edit CHANGELOG. One entry per merged PR (title,
`(#N)`, `@author`), grouped by conventional type. Dependabot / dependency
bumps go under Dependencies. Commits that reached `main` without a PR use
their subject. Skip `chore(release)` PRs. Previous tag is the highest semver
tag reachable from HEAD. PRs whose merge commit is reachable from that tag
are excluded. If the tag is not on HEAD's first-parent line, PRs merged at
or before the tag's commit date are excluded and the job warns. The first
0.3.0 prepare keeps leftover hand-written `## [Unreleased]` bullets under
**Previously documented**.

## Failures and reruns

- Prepare: re-run the workflow. Existing `chore/release-vX.Y.Z` branch/PR is
  updated (`--force-with-lease` on that branch only).
- GitHub release: re-run `release.yml`. If the zip and `.sha256` already exist
  on the release, the job skips.
- crates.io: re-run `publish.yml`. If that version is already on crates.io, the
  job skips.

Do not retag a published version to rewrite history.

## Out of scope

Winget manifests under `winget/manifests` are updated separately.
