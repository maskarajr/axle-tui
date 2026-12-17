# Changelog

All notable changes to axle-tui are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

## [0.3.1] - 2026-12-17

### Docs

- scannable features list ([#23](https://github.com/maskarajr/axle-tui/pull/23)) by @maskarajr

### Dependencies

- migrate windows crate to 0.101 ([#24](https://github.com/maskarajr/axle-tui/pull/24)) by @maskarajr

## [0.3.0] - 2026-12-17

### Features

- add scoop bucket and winget manifests ([#3](https://github.com/maskarajr/axle-tui/pull/3)) by @maskarajr
- add --json listing and headless --install --yes ([#5](https://github.com/maskarajr/axle-tui/pull/5)) by @maskarajr
- create restore point before driver install ([#19](https://github.com/maskarajr/axle-tui/pull/19)) by @maskarajr
- add History tab for WUA driver updates ([#20](https://github.com/maskarajr/axle-tui/pull/20)) by @maskarajr

### Bug Fixes

- show axle-tui in --help output ([#2](https://github.com/maskarajr/axle-tui/pull/2)) by @maskarajr

### Docs

- record released changes in a changelog
- rewrite README as full public reference ([#15](https://github.com/maskarajr/axle-tui/pull/15)) by @maskarajr

### CI/Build

- use the changelog section as the GitHub release body
- publish crate releases through a trusted publisher
- publish crates.io from its own workflow
- build and test on pull requests ([#4](https://github.com/maskarajr/axle-tui/pull/4)) by @maskarajr
- add Dependabot and cargo audit ([#6](https://github.com/maskarajr/axle-tui/pull/6)) by @maskarajr
- prepare-release PR then manual tag publish ([#21](https://github.com/maskarajr/axle-tui/pull/21)) by @maskarajr

### Dependencies

- bump the cargo-minor-patch group across 1 directory with 4 updates ([#17](https://github.com/maskarajr/axle-tui/pull/17)) by @dependabot[bot]
- bump dtolnay/rust-toolchain from df2a88e9fe4098bad09cb42c3dec7187f15861fc to d915a31d3cb64096b97269d1c7dd6373c82e7d31 ([#16](https://github.com/maskarajr/axle-tui/pull/16)) by @dependabot[bot]
- bump actions/cache from 4 to 6 ([#8](https://github.com/maskarajr/axle-tui/pull/8)) by @dependabot[bot]
- bump actions/checkout from 4 to 7 ([#9](https://github.com/maskarajr/axle-tui/pull/9)) by @dependabot[bot]
- bump softprops/action-gh-release from 2 to 3 ([#7](https://github.com/maskarajr/axle-tui/pull/7)) by @dependabot[bot]
- bump indicatif from 0.17.11 to 0.18.6 ([#14](https://github.com/maskarajr/axle-tui/pull/14)) by @dependabot[bot]
- bump ratatui from 0.29.0 to 0.30.2 ([#13](https://github.com/maskarajr/axle-tui/pull/13)) by @dependabot[bot]
- bump crossterm from 0.28.1 to 0.29.0 ([#11](https://github.com/maskarajr/axle-tui/pull/11)) by @dependabot[bot]

### Previously documented

### Added

- TUI History tab (`h` / Tab) lists recent driver updates from Windows Update history (`IUpdateSearcher::QueryHistory`, latest 50 events, Drivers category).
- One System Restore point is created per install session (`SRSetRestorePoint`, description `axle-tui: before driver install`) before the shared download/install queue. Failure, disabled System Restore, or the 24h creation throttle is logged and shown as a warning; installs still run. `--no-restore-point` skips the call.
- `--list --json` prints the driver scan as JSON on stdout.
- `--install --yes` installs every available driver headlessly through the existing download/install queues.
- Documented exit codes: 0 success or nothing to install, 1 one or more failures, 2 bad usage, 3 reboot required after successful installs.
- Scoop bucket and ready-to-submit winget manifests for 0.2.0.

### Changed

- History list rows use a one-cell result glyph (`✓` / `!` / `✗` / `⊘`) plus a footer legend; the details panel still shows the full result text and HRESULT.
- History list has Date / Status / Driver column headers; the status glyph is centered in a fixed-width Status column.
- History list dates drop seconds and the year when it is the current year (`Dec 17 10:14`); older years stay `YYYY-MM-DD HH:MM`. Details keep the full stamp. Navigation hints show `[↑/↓] Move` (`j`/`k` still work).
- README rewritten as a public usage reference (TUI, CLI flags, exit codes, install paths).
- Dual-licensed as MIT OR Apache-2.0 (`LICENSE-MIT` and `LICENSE-APACHE`).

### Security

- Bump `serde_json` to 1.0.157 (`RUSTSEC-2026-0659`, `RUSTSEC-2026-0649`, `RUSTSEC-2026-0650`).

### Fixed

- History tab keeps driver installs whose `IUpdateHistoryEntry2::Categories` is empty by matching `UpdateIdentity.UpdateID` against an offline WUA `Type='Driver'` search, by matching `ClientApplicationID` to axle-tui's own session ID, pages up to 200 newest history events, and shows OLE `Date` in local time (UTC with a ` UTC` suffix if conversion fails).
- `--help` shows `axle-tui` instead of `driver-tui`.
- Download result code 4 is reported as a generic WUA `Failed` result, with HRESULT when present, not as an administrator requirement.
- The interactive TUI uses the same process exit codes as headless install after a session.

## [0.2.0] - 2026-10-26

### Added

- Driver scan and install go through Windows Update COM.
- Downloads and installs use separate queues. Up to 3 downloads run at once, smallest first. One installer runs after a package has downloaded. A base package installs before an extension. A successful install that needs a reboot stops the rest.

### Changed

- The package is published as `axle-tui` with crates.io categories set.

### Fixed

- An aborted install is no longer shown as a clean completion while rows stay pending.
- After a reboot is required, the session finishes without waiting for downloads that are already running.

## [0.1.0] - 2026-09-01

### Added

- First terminal release for installing pending Windows drivers through Windows Update.
- GitHub Actions builds a Windows zip when a version tag is pushed.

### Security

- Terminal text from driver titles is sanitized.

[Unreleased]: https://github.com/maskarajr/axle-tui/compare/v0.3.1...HEAD
[0.3.1]: https://github.com/maskarajr/axle-tui/compare/v0.3.0...v0.3.1
[0.3.0]: https://github.com/maskarajr/axle-tui/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/maskarajr/axle-tui/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/maskarajr/axle-tui/releases/tag/v0.1.0
