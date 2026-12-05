# ⚙️ Axle

**Axle** is a lightweight, terminal-driven Windows Driver Manager built with Rust and Ratatui. It interfaces directly with native Windows Update Agent (WUA) COM APIs to provide seamless, bloat-free inspection, staging, and installation of hardware driver updates.

### ✨ Features
- **Atomic Discovery:** Accurately separates actionable updates from reboot-staged drivers.
- **Minimal & Fast:** Clean terminal UI with zero telemetry or background bloat.
- **Safe Staging:** Up to three downloads run at once, smallest first. One installer runs after a download succeeds. An extension waits behind its base driver. A reboot stops the rest.
- **Native Integration:** Built-in UAC elevation and native COM session interop.

### 🔒 Security & Privileges
- **Administrator required:** The release binary embeds a `requireAdministrator` manifest. Windows prompts for UAC on launch. Driver download and installation need that elevation.
- **Trusted catalog only:** Updates are discovered and installed exclusively through the Windows Update Agent — Axle does not download from arbitrary URLs.
- **GUID-based install:** Selected drivers are installed by WUA update ID, not title alone. A selected update is dropped when another selected update lists that id as superseded.
- **Run from source you trust:** Build failures for the Windows resource manifest (icon/UAC) abort compilation rather than silently shipping a misconfigured binary.

### Install
```powershell
scoop bucket add axle https://github.com/maskarajr/axle-tui
scoop install axle/axle-tui
```
A winget package (`maskarajr.axle-tui`) is prepared under `winget/manifests/` and pending submission to [microsoft/winget-pkgs](https://github.com/microsoft/winget-pkgs).

### Usage
```powershell
# List pending drivers (headless)
axle-tui --list

# Same list as JSON on stdout (progress stays off stdout)
axle-tui --list --json

# Scan, then download/install every available driver (no TUI)
axle-tui --install --yes

# Interactive TUI (default)
axle-tui
```

`--json` requires `--list`. `--yes` requires `--install` (and `--install` requires `--yes`).

### Exit codes
| Code | Meaning |
|------|---------|
| 0 | Success, or nothing to install |
| 1 | One or more failures |
| 2 | Bad usage |
| 3 | Installs succeeded but a reboot is required |

These codes apply to `--install --yes` and to leaving the interactive TUI after an install session. Quitting the TUI without installing still exits 0.
