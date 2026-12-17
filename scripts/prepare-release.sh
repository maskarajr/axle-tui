#!/usr/bin/env bash
# Bump crate version, splice git-cliff notes into CHANGELOG, print VERSION/TAG.
# Env: INPUT_VERSION (optional X.Y.Z). Requires git-cliff, cargo, python3.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"

if ! command -v git-cliff >/dev/null 2>&1; then
  echo "error: git-cliff is required" >&2
  exit 1
fi
if ! command -v cargo >/dev/null 2>&1; then
  echo "error: cargo is required" >&2
  exit 1
fi
if ! command -v python3 >/dev/null 2>&1; then
  echo "error: python3 is required" >&2
  exit 1
fi

CURRENT="$(cargo metadata --no-deps --format-version 1 | python3 -c '
import json, sys
meta = json.load(sys.stdin)
pkgs = [p for p in meta["packages"] if p["name"] == "axle-tui"]
if len(pkgs) != 1:
    sys.stderr.write("error: expected exactly one package named axle-tui\n")
    sys.exit(1)
print(pkgs[0]["version"])
')"

RAW="${INPUT_VERSION:-}"
RAW="${RAW#v}"
if [[ -n "$RAW" ]]; then
  VERSION="$RAW"
else
  VERSION="$(GIT_CLIFF_OFFLINE=true git cliff --bumped-version | tr -d '[:space:]')"
  VERSION="${VERSION#v}"
fi

if [[ ! "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "error: version must be MAJOR.MINOR.PATCH, got: ${VERSION}" >&2
  exit 1
fi

python3 - "$CURRENT" "$VERSION" <<'PY'
import sys

def parse(v):
    parts = v.split(".")
    if len(parts) != 3 or not all(p.isdigit() for p in parts):
        raise SystemExit(f"error: not strict semver: {v}")
    return tuple(int(p) for p in parts)

cur, new = parse(sys.argv[1]), parse(sys.argv[2])
if new <= cur:
    raise SystemExit(
        f"error: computed version {sys.argv[2]} is not greater than current {sys.argv[1]}"
    )
PY

TAG="v${VERSION}"
REMOTE="${GITHUB_REPOSITORY:+https://github.com/${GITHUB_REPOSITORY}.git}"
REMOTE="${REMOTE:-origin}"
set +e
git ls-remote --exit-code --tags "$REMOTE" "refs/tags/${TAG}" >/dev/null 2>&1
ls_status=$?
set -e
if [[ "$ls_status" -eq 0 ]]; then
  echo "error: tag ${TAG} already exists on ${REMOTE}" >&2
  exit 1
elif [[ "$ls_status" -ne 2 ]]; then
  echo "error: git ls-remote failed for ${TAG} (exit ${ls_status})" >&2
  exit 1
fi

python3 - "$VERSION" <<'PY'
from pathlib import Path
import sys

version = sys.argv[1]
path = Path("Cargo.toml")
text = path.read_text()
lines = text.splitlines(True)
in_package = False
replaced = False
out = []
for line in lines:
    stripped = line.strip()
    if stripped.startswith("[") and stripped.endswith("]"):
        in_package = stripped == "[package]"
        out.append(line)
        continue
    if in_package and stripped.startswith("version") and not replaced:
        out.append(f'version = "{version}"\n')
        replaced = True
        continue
    out.append(line)
if not replaced:
    raise SystemExit("error: did not find [package] version in Cargo.toml")
path.write_text("".join(out))
PY

python3 - "$VERSION" <<'PY'
from pathlib import Path
import sys

version = sys.argv[1]
path = Path("Cargo.lock")
lines = path.read_text().splitlines(True)
out = []
in_pkg = False
name = None
replaced = False
for line in lines:
    if line.startswith("[[package]]"):
        in_pkg = True
        name = None
        out.append(line)
        continue
    if in_pkg and line.startswith("name = "):
        name = line
        out.append(line)
        continue
    if in_pkg and line.startswith("version = ") and name == 'name = "axle-tui"\n':
        out.append(f'version = "{version}"\n')
        replaced = True
        in_pkg = False
        continue
    if line.startswith("[") or line.startswith("[["):
        in_pkg = False
    out.append(line)
if not replaced:
    raise SystemExit("error: did not find axle-tui version in Cargo.lock")
path.write_text("".join(out))
PY

cargo metadata --locked --no-deps --format-version 1 >/dev/null

SECTION="$(mktemp)"
git cliff --unreleased --tag "$TAG" --strip all >"$SECTION"

python3 - "$VERSION" "$TAG" "$SECTION" <<'PY'
from pathlib import Path
import re
import sys

version, tag, section_path = sys.argv[1], sys.argv[2], sys.argv[3]
changelog = Path("CHANGELOG.md")
text = changelog.read_text()
generated = Path(section_path).read_text().strip() + "\n"

header_end = text.find("## [")
if header_end < 0:
    raise SystemExit("error: CHANGELOG.md has no ## [ heading")
header = text[:header_end]
rest = text[header_end:]

unreleased = ""
released = rest
m = re.match(r"^## \[Unreleased\]\s*\n", rest)
if m:
    rest_after = rest[m.end() :]
    nxt = re.search(r"^## \[", rest_after, re.M)
    if nxt:
        unreleased = rest_after[: nxt.start()]
        released = rest_after[nxt.start() :]
    else:
        unreleased = rest_after
        released = ""

unreleased_body = unreleased.strip()
if unreleased_body:
    generated = generated.rstrip() + "\n\n### Previously documented\n\n" + unreleased_body + "\n"

empty_unreleased = "## [Unreleased]\n\n"
repo = "https://github.com/maskarajr/axle-tui"
# Drop old Unreleased compare line; insert Unreleased + new version.
released_no_unreleased_link = re.sub(
    r"^\[Unreleased\]:.*\n", "", released, count=1, flags=re.M
)
prev_tag_m = re.search(r"^## \[([0-9]+\.[0-9]+\.[0-9]+)\]", released, re.M)
prev = prev_tag_m.group(1) if prev_tag_m else None
links = f"[Unreleased]: {repo}/compare/{tag}...HEAD\n"
if prev:
    links += f"[{version}]: {repo}/compare/v{prev}...{tag}\n"
# Keep remaining version links already in released_no_unreleased_link footer.
footer_m = re.search(r"^\[", released_no_unreleased_link, re.M)
if footer_m:
    body = released_no_unreleased_link[: footer_m.start()]
    old_links = released_no_unreleased_link[footer_m.start() :]
    old_links = re.sub(rf"^\[{re.escape(version)}\]:.*\n", "", old_links, flags=re.M)
    new_released = body.rstrip() + "\n\n" + links + old_links
else:
    new_released = released_no_unreleased_link.rstrip() + "\n\n" + links

out = header + empty_unreleased + generated + "\n" + new_released.lstrip()
if not out.endswith("\n"):
    out += "\n"
changelog.write_text(out)
PY
rm -f "$SECTION"

if [[ -n "${GITHUB_OUTPUT:-}" ]]; then
  printf 'version=%s\n' "$VERSION" >>"$GITHUB_OUTPUT"
  printf 'tag=%s\n' "$TAG" >>"$GITHUB_OUTPUT"
  printf 'branch=%s\n' "chore/release-v${VERSION}" >>"$GITHUB_OUTPUT"
fi
printf 'version=%s\ntag=%s\nbranch=chore/release-v%s\n' "$VERSION" "$TAG" "$VERSION"
