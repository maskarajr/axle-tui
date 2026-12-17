use crate::exit::{EXIT_HELP, ExitStatus};
use clap::Parser;
use std::error::Error;
use std::process::ExitCode;

#[cfg(test)]
use std::io::Write;

mod cli;
mod exit;
mod history;
mod restore;
mod sanitize;
mod session;
mod tui;
mod wua;

#[derive(Parser, Debug)]
#[command(
    name = "axle-tui",
    about = "TUI & CLI driver updater for Windows",
    after_help = EXIT_HELP
)]
struct CliArgs {
    /// List pending driver updates without opening the full TUI
    #[arg(short, long)]
    list: bool,

    /// Print the `--list` scan result as JSON on stdout
    #[arg(long, requires = "list")]
    json: bool,

    /// Download and install every available driver update without the TUI
    #[arg(long, requires = "yes")]
    install: bool,

    /// Confirm `--install` without a prompt
    #[arg(long, requires = "install")]
    yes: bool,

    /// Skip creating a System Restore point before install
    #[arg(long)]
    no_restore_point: bool,
}

#[tokio::main]
async fn main() -> ExitCode {
    match run().await {
        Ok(status) => ExitCode::from(status as u8),
        Err(err) => {
            eprintln!("{err}");
            ExitCode::from(ExitStatus::Failure as u8)
        }
    }
}

async fn run() -> Result<ExitStatus, Box<dyn Error>> {
    let args = CliArgs::parse();

    if args.install {
        cli::run_install_yes_mode(!args.no_restore_point).await
    } else if args.list {
        cli::run_list_mode(args.json).await
    } else {
        tui::run_tui(!args.no_restore_point).await
    }
}

#[test]
#[ignore = "contacts Windows Update"]
fn com_scan_returns_a_result() {
    let result = wua::fetch_driver_state_com().expect("com scan");
    println!(
        "pending.len()={} staged.len()={}",
        result.pending.len(),
        result.staged.len()
    );
}

#[test]
#[ignore = "downloads and installs every pending driver"]
fn com_install_pending_drivers() {
    assert_eq!(
        std::env::var("AXLE_LIVE_INSTALL").ok().as_deref(),
        Some("1"),
        "refusing to install without AXLE_LIVE_INSTALL=1"
    );
    let scan = wua::fetch_driver_state_com().expect("com scan");
    let targets: Vec<wua::InstallTarget> = scan
        .pending
        .iter()
        .map(|entry| wua::InstallTarget {
            update_id: entry.update_id.clone(),
            title: entry.title.clone(),
            max_download_size: entry.max_download_size,
            driver_class: entry.driver_class.clone(),
        })
        .collect();
    let log_path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".audit/live-e2e.log");
    let mut log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
        .expect("live log");
    let _ = writeln!(log, "pending {}", targets.len());
    for target in &targets {
        let _ = writeln!(log, "queue\t{}\t{}", target.update_id, target.title);
        println!("queue\t{}\t{}", target.update_id, target.title);
    }
    let _ = log.flush();
    assert!(!targets.is_empty(), "no pending drivers to install");
    let expected = targets.len();
    let (tx, rx) = std::sync::mpsc::channel();
    let worker = std::thread::spawn(move || wua::stream_install_selected(targets, tx, true));
    let mut finished = 0usize;
    let mut all_finished = false;
    while let Ok(event) = rx.recv() {
        let _ = writeln!(log, "{event:?}");
        let _ = log.flush();
        println!("{event:?}");
        match &event {
            wua::InstallEvent::ItemFinished { .. } => finished += 1,
            wua::InstallEvent::AllFinished { .. } => all_finished = true,
            wua::InstallEvent::FatalError { error } => panic!("{error}"),
            _ => {}
        }
    }
    worker.join().expect("install thread");
    assert!(all_finished, "install ended without AllFinished");
    assert_eq!(finished, expected, "missing per-driver results");
}

#[cfg(test)]
mod cli_flag_tests {
    use super::CliArgs;
    use clap::{CommandFactory, Parser, error::ErrorKind};

    #[test]
    fn json_requires_list() {
        let err = CliArgs::try_parse_from(["axle-tui", "--json"]).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::MissingRequiredArgument);
    }

    #[test]
    fn yes_requires_install() {
        let err = CliArgs::try_parse_from(["axle-tui", "--yes"]).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::MissingRequiredArgument);
    }

    #[test]
    fn install_requires_yes() {
        let err = CliArgs::try_parse_from(["axle-tui", "--install"]).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::MissingRequiredArgument);
    }

    #[test]
    fn no_restore_point_is_optional() {
        let args =
            CliArgs::try_parse_from(["axle-tui", "--install", "--yes", "--no-restore-point"])
                .expect("parse");
        assert!(args.install);
        assert!(args.yes);
        assert!(args.no_restore_point);
    }

    #[test]
    fn help_documents_exit_codes() {
        let mut command = CliArgs::command();
        let mut help = Vec::new();
        command.write_long_help(&mut help).expect("help");
        let help = String::from_utf8(help).expect("utf8 help");
        assert!(help.contains("0  Success, or nothing to install"));
        assert!(help.contains("1  One or more failures"));
        assert!(help.contains("2  Bad usage"));
        assert!(help.contains("3  Installs succeeded but a reboot is required"));
    }
}
