use crate::exit::{ExitStatus, from_session};
use crate::sanitize::sanitize_terminal_text;
use crate::session::{self, Job, QueueItem, Session};
use crate::wua::{
    DriverInstallStatus, DriverScanResult, InstallEvent, InstallTarget, fetch_driver_state_com,
    stream_install_selected,
};
use indicatif::{ProgressBar, ProgressStyle};
use std::error::Error;
use std::io::{self, Write};
use std::sync::mpsc;
use std::thread;

#[derive(Debug, PartialEq, Eq)]
enum HeadlessScan<T, E> {
    Failed(E),
    Empty(T),
    Ready(T),
}

fn classify_headless_scan<T, E>(
    scan: Result<T, E>,
    is_empty: impl FnOnce(&T) -> bool,
) -> HeadlessScan<T, E> {
    match scan {
        Err(err) => HeadlessScan::Failed(err),
        Ok(value) if is_empty(&value) => HeadlessScan::Empty(value),
        Ok(value) => HeadlessScan::Ready(value),
    }
}

fn headless_scan_exit<T, E>(decision: &HeadlessScan<T, E>) -> Option<ExitStatus> {
    match decision {
        HeadlessScan::Failed(_) => Some(ExitStatus::Failure),
        HeadlessScan::Empty(_) => Some(ExitStatus::Success),
        HeadlessScan::Ready(_) => None,
    }
}

fn take_headless_scan(
    scan: windows::core::Result<DriverScanResult>,
) -> Result<DriverScanResult, ExitStatus> {
    match classify_headless_scan(scan, |_| false) {
        HeadlessScan::Failed(err) => {
            eprintln!("axle: catalog scan failed: {err}");
            Err(ExitStatus::Failure)
        }
        HeadlessScan::Empty(result) | HeadlessScan::Ready(result) => Ok(result),
    }
}

pub async fn run_list_mode(json: bool) -> Result<ExitStatus, Box<dyn Error>> {
    let scan = if json {
        tokio::task::spawn_blocking(fetch_driver_state_com).await?
    } else {
        let pb = ProgressBar::new_spinner();
        pb.set_style(
            ProgressStyle::default_spinner()
                .tick_chars("⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏")
                .template("{spinner:.cyan} {msg}")?,
        );
        pb.set_message("Scanning Microsoft Update Catalog & staged drivers...");
        pb.enable_steady_tick(std::time::Duration::from_millis(80));
        let scan = tokio::task::spawn_blocking(fetch_driver_state_com).await?;
        pb.finish_and_clear();
        scan
    };
    let scan_result = match take_headless_scan(scan) {
        Ok(result) => result,
        Err(status) => return Ok(status),
    };

    if json {
        let mut stdout = io::stdout().lock();
        serde_json::to_writer(&mut stdout, &scan_result)?;
        stdout.write_all(b"\n")?;
        return Ok(ExitStatus::Success);
    }

    if scan_result.pending.is_empty() && scan_result.staged.is_empty() {
        println!("No pending driver updates found.");
        return Ok(ExitStatus::Success);
    }

    if !scan_result.pending.is_empty() {
        println!("Available Driver Updates ({}):", scan_result.pending.len());
        println!(
            "{:<4} {:<55} {:<15} {:<10}",
            "#", "Title", "Provider", "Size"
        );
        println!("{}", "-".repeat(88));
        for (i, d) in scan_result.pending.iter().enumerate() {
            let size = format!("{} KB", d.max_download_size.unwrap_or(0) / 1024);
            let title = truncate_title(sanitize_terminal_text(&d.title));
            println!(
                "{:<4} {:<55} {:<15} {:<10}",
                i + 1,
                title,
                sanitize_terminal_text(d.driver_provider.as_deref().unwrap_or("Unknown")),
                size
            );
        }
        println!();
    }

    if !scan_result.staged.is_empty() {
        println!(
            "Staged / Reboot Pending Drivers ({}):",
            scan_result.staged.len()
        );
        println!("{:<4} {:<55} {:<25}", "#", "Title", "Status");
        println!("{}", "-".repeat(88));
        for (i, s) in scan_result.staged.iter().enumerate() {
            let title = truncate_title(sanitize_terminal_text(&s.title));
            println!("{:<4} {:<55} {:<25}", i + 1, title, "Awaiting Reboot");
        }
    }

    Ok(ExitStatus::Success)
}

pub async fn run_install_yes_mode(create_restore: bool) -> Result<ExitStatus, Box<dyn Error>> {
    eprintln!("Scanning Microsoft Update Catalog & staged drivers...");
    let scan = tokio::task::spawn_blocking(fetch_driver_state_com).await?;
    let scan_result = match take_headless_scan(scan) {
        Ok(result) => result,
        Err(status) => return Ok(status),
    };
    let selected: Vec<Job> = scan_result
        .pending
        .iter()
        .map(|entry| Job {
            update_id: entry.update_id.clone(),
            title: entry.title.clone(),
            max_download_size: entry.max_download_size,
            driver_class: entry.driver_class.clone(),
            superseded_update_ids: entry.superseded_update_ids.clone(),
        })
        .collect();
    let jobs = session::plan(&selected);
    if jobs.is_empty() {
        eprintln!("Nothing to install.");
        return Ok(ExitStatus::Success);
    }

    let queue: Vec<QueueItem> = jobs
        .iter()
        .map(|job| QueueItem {
            update_id: job.update_id.clone(),
            title: job.title.clone(),
            status: DriverInstallStatus::Queued,
            message: String::new(),
        })
        .collect();
    let targets: Vec<InstallTarget> = jobs
        .iter()
        .map(|job| InstallTarget {
            update_id: job.update_id.clone(),
            title: job.title.clone(),
            max_download_size: job.max_download_size,
            driver_class: job.driver_class.clone(),
        })
        .collect();

    let mut session = Session {
        queue,
        staged: scan_result.staged,
        status_text: String::from("installing"),
        finish: None,
    };
    let (tx, rx) = mpsc::channel();
    let worker = thread::spawn(move || stream_install_selected(targets, tx, create_restore));
    while let Ok(event) = rx.recv() {
        log_install_event(&event);
        session = session::apply(&session, &event);
    }
    worker
        .join()
        .map_err(|_| String::from("install thread panicked"))?;
    eprintln!("{}", session.status_text);
    Ok(from_session(&session))
}

fn log_install_event(event: &InstallEvent) {
    match event {
        InstallEvent::ItemDownloading { index, title } => {
            eprintln!(
                "downloading [{index}] {}",
                sanitize_terminal_text(title)
            );
        }
        InstallEvent::ItemInstalling { index, title } => {
            eprintln!(
                "installing [{index}] {}",
                sanitize_terminal_text(title)
            );
        }
        InstallEvent::ItemFinished {
            index,
            title,
            success,
            reboot_required,
            message,
        } => {
            eprintln!(
                "finished [{index}] {} success={success} reboot_required={reboot_required} {}",
                sanitize_terminal_text(title),
                sanitize_terminal_text(message)
            );
        }
        InstallEvent::AllFinished { reboot_required } => {
            eprintln!("all finished reboot_required={reboot_required}");
        }
        InstallEvent::FatalError { error } => {
            eprintln!("fatal: {}", sanitize_terminal_text(error));
        }
        InstallEvent::RestorePoint { sequence, warning } => match (sequence, warning) {
            (_, Some(warning)) => {
                let seq = sequence
                    .map(|n| format!(" sequence={n}"))
                    .unwrap_or_default();
                eprintln!(
                    "restore point warning:{seq} {}",
                    sanitize_terminal_text(warning)
                );
            }
            (Some(sequence), None) => {
                eprintln!("restore point sequence={sequence}");
            }
            (None, None) => {}
        },
    }
}

fn truncate_title(safe_title: String) -> String {
    if safe_title.len() > 52 {
        let mut end = 50;
        while !safe_title.is_char_boundary(end) {
            end -= 1;
        }
        format!("{}...", &safe_title[..end])
    } else {
        safe_title
    }
}

#[cfg(test)]
mod tests {
    use super::{HeadlessScan, classify_headless_scan, headless_scan_exit, truncate_title};
    use crate::exit::ExitStatus;

    #[test]
    fn truncates_on_char_boundary() {
        let mut title = "a".repeat(49);
        title.push('\u{00E9}');
        title.push_str("tail");
        let truncated = truncate_title(title);
        assert_eq!(truncated, format!("{}...", "a".repeat(49)));
        assert!(truncated.ends_with("..."));
        assert!(!truncated.contains('\u{00E9}'));
    }

    #[test]
    fn failed_catalog_scan_is_exit_one() {
        let decision = classify_headless_scan(Result::<(), &str>::Err("catalog scan failed"), |_| {
            true
        });
        assert!(matches!(decision, HeadlessScan::Failed(_)));
        assert_eq!(headless_scan_exit(&decision), Some(ExitStatus::Failure));
    }

    #[test]
    fn empty_catalog_scan_is_success_nothing_to_install() {
        let decision = classify_headless_scan(Result::<(), &str>::Ok(()), |_| true);
        assert!(matches!(decision, HeadlessScan::Empty(_)));
        assert_eq!(headless_scan_exit(&decision), Some(ExitStatus::Success));
    }

    #[test]
    fn nonempty_catalog_scan_is_not_an_early_exit() {
        let decision = classify_headless_scan(Result::<(), &str>::Ok(()), |_| false);
        assert!(matches!(decision, HeadlessScan::Ready(_)));
        assert_eq!(headless_scan_exit(&decision), None);
    }
}
