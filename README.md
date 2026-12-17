# axle-tui

A lightweight, terminal-driven Windows driver manager.

axle-tui scans for pending hardware driver updates through the Windows Update
Agent (WUA) COM APIs, lets you inspect and select them in a terminal UI, then
downloads and installs the chosen packages. It also has a headless CLI for
listing and installing those updates without opening the TUI.

[![CI](https://github.com/maskarajr/axle-tui/actions/workflows/ci.yml/badge.svg)](https://github.com/maskarajr/axle-tui/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/maskarajr/axle-tui)](https://github.com/maskarajr/axle-tui/releases)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](#license)

See [CHANGELOG.md](CHANGELOG.md) for release history.

## Contents

- [Features](#features)
  - [Scan and install](#scan-and-install)
  - [Track](#track)
  - [Automate](#automate)
- [Requirements](#requirements)
- [Install](#install)
- [Usage](#usage)
  - [Interactive TUI](#interactive-tui)
  - [Key bindings](#key-bindings)
  - [Headless CLI](#headless-cli)
- [Exit codes](#exit-codes)
- [How it works](#how-it-works)
  - [Catalog scan](#catalog-scan)
  - [Selection](#selection)
  - [Supersedence](#supersedence)
  - [Download and install queues](#download-and-install-queues)
  - [History tab](#history-tab)
  - [Progress](#progress)
  - [Operation log](#operation-log)
  - [System Restore](#system-restore)
  - [Trusted source](#trusted-source)
- [Safety](#safety)
- [Logs and troubleshooting](#logs-and-troubleshooting)
- [Contributing](#contributing)
- [License](#license)

## Features

### Scan and install

- **Catalog scan.** Finds pending hardware drivers through Windows Update.
  Pending packages are listed separately from drivers already waiting on a
  reboot.
- **Selection.** Toggle individual drivers or select all in the TUI, then
  install only that set. Headless `--install --yes` plans every pending update.
- **Supersedence.** Drops a selected update when another selected update
  supersedes it. Titles are not parsed as versions.
- **Download and install.** Up to three downloads run at once; installs run
  one at a time after that package's download succeeds, and stop when a
  successful install needs a reboot.
- **System Restore.** Creates one restore point before each install session.
  `--no-restore-point` skips this. Installs are not blocked if creation fails.
- **Trusted source.** Only official Windows Update packages, by update id —
  not arbitrary URLs.

### Track

- **History.** The History tab lists past driver installs from Windows Update
  history.
- **Progress.** Live per-item queue status and a progress gauge while
  installing. Headless install prints the same events to stderr.
- **Operation log.** TUI installs append events to an operation log (see
  [Logs and troubleshooting](#logs-and-troubleshooting)). Headless install
  does not write that file.

### Automate

- **Headless CLI.** Scriptable `--list` / `--install --yes`, JSON on stdout
  with `--list --json`, and documented [exit codes](#exit-codes).

## Requirements

- **Windows, 64-bit.** Release zips and the Scoop bucket ship
  `x86_64-pc-windows-msvc` (`axle-tui.exe`). The code talks to Win32 WUA COM;
  it does not run on other operating systems.
- **Internet.** Catalog search uses the Windows Update service. Offline
  machines will not see pending catalog updates.
- **Administrator for download and install.** A non-admin process can scan.
  Downloads and installs still need elevation. The **release** binary embeds a
  `requireAdministrator` manifest, so Windows prompts for UAC on launch. Debug
  / `cargo test` builds use `asInvoker` so tests can start without elevation.
  `cargo install --path .` produces a release binary and still raises UAC.

## Install

| Method | Command |
| --- | --- |
| Scoop | `scoop bucket add axle https://github.com/maskarajr/axle-tui` then `scoop install axle/axle-tui` |
| winget | Pending submission to [microsoft/winget-pkgs](https://github.com/microsoft/winget-pkgs). Local manifests: `winget install --manifest winget/manifests/m/maskarajr/axle-tui/0.2.0` |
| Release zip | Download `axle-v0.2.0-x86_64-windows.zip` from [Releases](https://github.com/maskarajr/axle-tui/releases) |
| From source | On Windows: `cargo build --release` |

### Scoop

```powershell
scoop bucket add axle https://github.com/maskarajr/axle-tui
scoop install axle/axle-tui
```

The bucket manifest is [`bucket/axle-tui.json`](bucket/axle-tui.json). The
binary is `axle-tui.exe` on PATH.

### winget

A package id `maskarajr.axle-tui` is prepared under
[`winget/manifests/`](winget/manifests/) and is **not** listed as published on
winget-pkgs yet. Until that lands:

```powershell
winget install --manifest winget/manifests/m/maskarajr/axle-tui/0.2.0
```

### Release zip

GitHub Releases (tag `v*.*.*`) attach:

- `axle-v{version}-x86_64-windows.zip` (`axle-tui.exe`, README, CHANGELOG, LICENSE-MIT, LICENSE-APACHE)
- `axle-v{version}-x86_64-windows.zip.sha256`

Verify the archive, then extract:

```powershell
Get-FileHash .\axle-v0.2.0-x86_64-windows.zip -Algorithm SHA256
Get-Content .\axle-v0.2.0-x86_64-windows.zip.sha256
# hashes must match; then expand the zip and run axle-tui.exe
```

### Build from source

Requires [Rust](https://rustup.rs/) (this crate uses edition 2024) and a
Windows host. `build.rs` uses `winres` to embed `app_icon.ico` and the UAC
manifest; that step is meant to run on Windows.

```powershell
git clone https://github.com/maskarajr/axle-tui
cd axle-tui
cargo build --release
# binary: target\release\axle-tui.exe
```

`cargo install --path .` installs to `%USERPROFILE%\.cargo\bin\axle-tui.exe`.
Reinstalling the same version needs `--force`. A higher version replaces an
older one.

## Usage

```powershell
axle-tui              # interactive TUI (default)
axle-tui --list       # headless table of pending and staged drivers
axle-tui --help
axle-tui --version
```

`--help` / `-h` and `--version` / `-V` come from clap. `--list` also has `-l`.

If `--install --yes` is present, that path runs even when `--list` is also
passed.

### Interactive TUI

One screen, five panels. **Updates** is the default; **History** replaces the
available-list and details panels when you press `h` or Tab.

1. **Session status** — scanning, browsing, installing (inputs locked), or
   finished. History adds `— History` to the browsing title.
2. **Available driver updates** (Updates tab) — pending catalog packages with
   `[ ]` / `[x]`. Highlighted row is the current selection. **History tab** —
   latest driver rows from Windows Update history (see
   [History tab](#history-tab)).
3. **Driver details** (Updates) — title, provider, class, and payload size
   (KB) for the highlighted row. Missing provider shows as `Microsoft / OEM`;
   missing class as `Hardware Extension`. **History details** — date, result,
   title, and HRESULT when Failed.
4. **Staged / reboot pending (read-only)** — drivers already waiting on a
   reboot. They are not selectable for install.
5. **Installation queue** — live status for the current plan. Empty until you
   press Enter with at least one selected driver that survives the plan.

While installing, a gauge replaces the footer (`Installing (Inputs Locked)`).
`q` / Esc do not quit during that state.

Start the TUI, wait for the scan, select drivers, press Enter. After a clean
finish you can press `r` to scan again.

### Key bindings

| Key | Updates (browsing) | History | Installing | Finished / scanning |
| --- | --- | --- | --- | --- |
| `h` / Tab | Open History (loads once, lazily) | Tab returns to Updates | — | Open History |
| `u` | — | Updates tab | — | — |
| `j` / Down | Next driver | Next history row | Next driver | Next driver (Updates) |
| `k` / Up | Previous driver | Previous history row | Previous driver | Previous driver (Updates) |
| Space | Toggle highlight | — | — | — |
| `a` | Select all, or clear all if every row is selected | — | — | — |
| Enter | Plan and install selected drivers | — | — | — |
| `r` | Rescan catalog (clears the queue) | Reload history | — | Rescan catalog (clears the queue) |
| `q` / Esc | Quit | Quit | — | Quit |

Lists wrap from last to first. Enter does nothing if the plan is empty (nothing
selected, or every selected id is superseded by another selected update).

### Headless CLI

| Flag | Meaning | Constraints |
| --- | --- | --- |
| `-l`, `--list` | Scan and print pending / staged drivers; no TUI | — |
| `--json` | Write the `--list` scan as JSON on stdout | Requires `--list` |
| `--install` | Download and install every planned pending driver | Requires `--yes` |
| `--yes` | Confirm `--install` (no extra prompt) | Requires `--install` |
| `--no-restore-point` | Do not create a System Restore point before install | Optional |

`--json` without `--list`, `--install` without `--yes`, or `--yes` without
`--install` is bad usage (exit 2). `--list --json` does not draw the spinner;
stdout is JSON only. Scan progress for `--list` without `--json` uses a
spinner; `--install --yes` logs to stderr.

```powershell
# Pending and staged tables
axle-tui --list

# JSON on stdout (shape matches the serialized scan struct)
axle-tui --list --json

# Scan, plan, download, and install every remaining pending driver
axle-tui --install --yes
```

`--list` without JSON prints `Available Driver Updates` (title, provider, size)
and `Staged / Reboot Pending Drivers` (title, status `Awaiting Reboot`). Empty
both lists: `No pending driver updates found.` (exit 0).

`--install --yes` scans, maps every **pending** entry into the same plan as the
TUI, then runs the download/install queues. Staged / reboot-pending rows are
not installed. If the plan is empty it prints `Nothing to install.` and exits
0. Per-item lines go to stderr (`downloading`, `installing`, `finished`,
`all finished`, `restore point`, or `fatal`). Restore-point success prints
`restore point sequence=N`; skip/fail prints `restore point warning:` and
still continues the queue.

Trimmed `--list --json` example (field names are as serialized; pending entries
use PascalCase, `staged[].title` is camelCase):

```json
{
  "pending": [
    {
      "Title": "Intel Display",
      "UpdateId": "id-1",
      "MaxDownloadSize": 1024,
      "DriverClass": "Display",
      "DriverProvider": "Intel",
      "SupersededUpdateIds": ["old-id"]
    }
  ],
  "staged": [
    {
      "title": "Awaiting reboot"
    }
  ]
}
```

`MaxDownloadSize` is bytes. Optional fields may be omitted or null.

## Exit codes

| Code | Meaning |
| --- | --- |
| 0 | Success, or nothing to install |
| 1 | One or more failures |
| 2 | Bad usage (clap) |
| 3 | Installs succeeded but a reboot is required |

Exit 3 is used when the session finished cleanly, at least one install needs a
reboot, and the only "failures" (if any) are remaining items stopped because a
reboot is required. A real install/download failure is exit 1 even if a reboot
was also flagged. A missing or unclean finish (`Install did not finish
cleanly.` / `No item result arrived`) is exit 1.

These codes apply to `--install --yes` and to leaving the interactive TUI after
an install session (`AllFinished` or a fatal error). Quitting the TUI without
installing still exits 0.

## How it works

### Catalog scan

Searches Windows Update (`ServerSelection` = Windows Update)
with `IsInstalled=0 and Type='Driver'`. Pending updates are listed separately
from staged / reboot-pending drivers (catalog reboot flags plus Windows Update
`RebootRequired` registry values, with history used to name those IDs).

### Selection

In the TUI, toggle individual drivers or select all, then
install only the selected set. Headless `--install --yes` plans every pending
update.

### Supersedence

A selected update is dropped from the install plan when
another selected update lists its id in `SupersededUpdateIDs`. Titles are not
parsed as versions.

### Download and install queues

Up to three downloads at once, smallest
`MaxDownloadSize` first (ties keep plan order). Each download or install uses
its own WUA session. One installer runs at a time, after that package's
download succeeds. A failed download does not enter the install queue. A
non-extension package installs before an extension (title or driver class
contains `extension`, ASCII case-insensitive); same rank keeps the earlier
plan index. A successful install that requires reboot stops further installs;
remaining packages fail with `Install stopped because a reboot is required`.

### History tab

`h` or Tab opens History. The first open (and `r` while
that tab is active) reads WUA `IUpdateSearcher::QueryHistory` on a
background thread: total count, then up to 200 newest events in pages of
50. Rows are kept when `IUpdateHistoryEntry2::Categories` includes the
Drivers category GUID (`ebfc9e0a-0498-422a-a9e9-7c40d25514f7`) or a
category name containing `driver` (ASCII, case-insensitive), or when
`UpdateIdentity.UpdateID` matches a driver from one offline
`IUpdateSearcher::Search("IsInstalled=1 and Type='Driver' or IsInstalled=0 and Type='Driver'")`
call, or when `ClientApplicationID` equals the ID axle-tui sets on its
`IUpdateSession` (axle-tui only installs drivers). Titles are not used to
classify. If that catalog search fails, the tab keeps category matches
and axle-tui-client rows, and reports the failure in the status line.
`IUpdateHistoryEntry` has no `Type='Driver'` field. List headers: Date,
Status, Driver. Date is local (OLE `Date` is UTC; converted with `SystemTimeToTzSpecificLocalTime`,
or shown with a ` UTC` suffix if conversion fails; list stamps drop seconds
and the year when it is the current year, padded to a fixed width; details
keep `YYYY-MM-DD HH:MM:SS`). Status is a fixed-width column with a centered
one-cell result glyph (`✓` succeeded, `!` succeeded with errors, `✗` failed, `⊘`
aborted, `…` in progress, `·` otherwise). Driver is the title (HRESULT hex
prefix on Failed). The History footer has a short glyph legend. History Details
still shows the full `OperationResultCode` text and HRESULT. Loading, empty (`No driver
updates in Windows Update history`), and COM error states are shown; COM
errors do not crash the TUI. `u` or Tab returns to Updates.

### Progress

The TUI shows per-item queue status (queued, downloading,
installing, success, failed) and a progress gauge while installing. Headless
install prints the same events to stderr.

### Operation log

During TUI installs, events are appended to `ops.log`
(see [Logs and troubleshooting](#logs-and-troubleshooting)). Headless install
does not write that file.

### System Restore

Right before the download/install queue starts (TUI Enter
and `--install --yes`), axle-tui creates **one** restore point for the
session via `SRSetRestorePoint` (`srclient.dll`), description
`axle-tui: before driver install`. After the queue finishes it ends the
change; if the queue aborts it cancels that restore point. A failure,
disabled/unsupported System Restore, or Windows' 24-hour restore-point
frequency throttle is written to `ops.log` (TUI) and shown as a warning
(TUI session status / headless stderr). Installs are not blocked.
`--no-restore-point` skips this. Sequence number is logged on success.

### Trusted source

Packages are downloaded and installed by WUA update id
through Windows Update, not from arbitrary URLs.

## Safety

- Installing drivers changes the machine. Use an **Administrator** session and
  understand what you selected.
- **`--install --yes` installs every pending catalog driver that survives
  supersedence**, with no per-item confirmation beyond the flag itself. It does
  not install staged / reboot-pending entries. It does not skip unknown vendors.
- Before the install queue, axle-tui creates **one** System Restore point
  (`axle-tui: before driver install`) so you can roll the machine back. If
  System Restore is off, unsupported, throttled (Windows may skip a new point
  within 24 hours), or the call fails, a warning is shown and logged and
  installs continue. `--no-restore-point` skips creation.
- A successful install that reports reboot required **stops the rest of the
  queue**. Reboot before running another pass.
- Do not point `AXLE_LOG_DIR` at a symlink; a symlink directory or `ops.log` is
  refused (the link is not followed).

## Logs and troubleshooting

Default TUI install log:

`%LOCALAPPDATA%\axle-tui\ops.log`

`AXLE_LOG_DIR` overrides the **directory**; the file name stays `ops.log`. An
empty `AXLE_LOG_DIR`, or a missing `LOCALAPPDATA`, writes nothing. The
directory is created on the first logged event, not at install time. Tests
write no log unless `AXLE_LOG_DIR` is set.

| Symptom | What the code does |
| --- | --- |
| Download fails with result 4 | WUA `Failed`. Message: `Download failed: Failed (4)`, plus `HRESULT 0x…` when WUA returns one. Elevation is still required for a successful download. |
| `axle: catalog scan failed: ...` | WUA search failed. Headless `--list` / `--install` exit **1**. The TUI prints the same line to stderr and shows an empty pending list. |
| Exit 3 / "reboot is recommended" | At least one successful install needs a reboot; remaining installs were stopped. Reboot, then scan again. |
| `Install did not finish cleanly.` / `No item result arrived` | `AllFinished` arrived without a per-item result for every queued row. Those rows are Failed; `--install --yes` and quitting the TUI after that session exit **1**. |
| `Nothing to install.` | Pending list was empty or every pending id was superseded. Exit 0. |
| Help shows `axle-tui`, not `driver-tui` | Binary name is `axle-tui`. |

## Contributing

Pull requests run the [CI](.github/workflows/ci.yml) workflow: Windows `cargo
build --locked`, `cargo test`, and `clippy`, plus `cargo audit` on Ubuntu.
Please keep changes small and match existing style. User-facing behavior should
be described in this README. Release notes come from conventional PR titles
(see [RELEASING.md](RELEASING.md)); do not edit [CHANGELOG.md](CHANGELOG.md)
in feature PRs.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or
  <https://www.apache.org/licenses/LICENSE-2.0>)
- MIT license ([LICENSE-MIT](LICENSE-MIT) or
  <https://opensource.org/licenses/MIT>)

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in axle-tui by you, as defined in the Apache-2.0 license, shall be
dual licensed as above, without any additional terms or conditions.
