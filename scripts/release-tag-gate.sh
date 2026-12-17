#!/usr/bin/env bash
# Fail unless tag vX.Y.Z matches Cargo.toml and CHANGELOG has ## [X.Y.Z].
set -euo pipefail

if [[ "${1:-}" == "-h" || "${1:-}" == "--help" ]]; then
  echo "usage: scripts/release-tag-gate.sh [vX.Y.Z]" >&2
  echo "  TAG from argv, else \$RELEASE_TAG / \$GITHUB_REF_NAME" >&2
  exit 0
fi

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"

TAG="${1:-${RELEASE_TAG:-${GITHUB_REF_NAME:-}}}"
if [[ -z "$TAG" ]]; then
  echo "error: no tag (pass vX.Y.Z or set RELEASE_TAG)" >&2
  exit 1
fi
if [[ ! "$TAG" =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "error: tag must be vMAJOR.MINOR.PATCH, got: ${TAG}" >&2
  exit 1
fi
WANT="${TAG#v}"

if ! command -v cargo >/dev/null 2>&1; then
  echo "error: cargo is required" >&2
  exit 1
fi
PY=python3
if ! command -v python3 >/dev/null 2>&1; then
  PY=python
fi
if ! command -v "$PY" >/dev/null 2>&1; then
  echo "error: python3 or python is required" >&2
  exit 1
fi

HAVE="$(cargo metadata --no-deps --format-version 1 | "$PY" -c '
import json, sys
meta = json.load(sys.stdin)
pkgs = [p for p in meta["packages"] if p["name"] == "axle-tui"]
if len(pkgs) != 1:
    sys.stderr.write("error: expected exactly one package named axle-tui\n")
    sys.exit(1)
print(pkgs[0]["version"])
')"

if [[ "$HAVE" != "$WANT" ]]; then
  echo "error: tag ${TAG} does not match Cargo.toml version ${HAVE}" >&2
  exit 1
fi

if ! grep -E "^## \[${WANT}\]( |$)" CHANGELOG.md >/dev/null; then
  echo "error: CHANGELOG.md has no heading ## [${WANT}]" >&2
  exit 1
fi

echo "ok: tag ${TAG} matches Cargo.toml ${HAVE} and CHANGELOG ## [${WANT}]"
