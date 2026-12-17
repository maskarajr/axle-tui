use crate::session::{Finish, INSTALL_STOPPED_FOR_REBOOT, Session};
use crate::wua::DriverInstallStatus;

/// Process exit codes for the axle-tui CLI.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExitStatus {
    /// Success, or nothing to install.
    Success = 0,
    /// One or more failures.
    Failure = 1,
    /// Bad usage (clap default).
    Usage = 2,
    /// Installs succeeded but a reboot is required.
    RebootRequired = 3,
}

pub const EXIT_HELP: &str = "\
Exit codes:
  0  Success, or nothing to install
  1  One or more failures
  2  Bad usage
  3  Installs succeeded but a reboot is required";

fn is_install_failure(status: &DriverInstallStatus) -> bool {
    match status {
        DriverInstallStatus::Failed(message) if message == INSTALL_STOPPED_FOR_REBOOT => false,
        DriverInstallStatus::Failed(_) => true,
        _ => false,
    }
}

pub fn from_session(session: &Session) -> ExitStatus {
    let any_failed = session
        .queue
        .iter()
        .any(|item| is_install_failure(&item.status));
    match session.finish.as_ref() {
        Some(Finish {
            clean: true,
            reboot_required: true,
        }) if !any_failed => ExitStatus::RebootRequired,
        Some(Finish { clean: true, .. }) if !any_failed => ExitStatus::Success,
        _ => ExitStatus::Failure,
    }
}

/// Exit status after leaving the TUI. No completed install session stays 0.
pub fn from_tui_session(session: Option<&Session>) -> ExitStatus {
    match session {
        Some(session) if session.finish.is_some() => from_session(session),
        _ => ExitStatus::Success,
    }
}

#[cfg(test)]
mod tests {
    use super::{ExitStatus, from_session, from_tui_session};
    use crate::session::{Finish, QueueItem, Session};
    use crate::wua::DriverInstallStatus;

    fn item(status: DriverInstallStatus) -> QueueItem {
        QueueItem {
            update_id: String::from("id"),
            title: String::from("driver"),
            status,
            message: String::new(),
        }
    }

    fn session(queue: Vec<QueueItem>, finish: Option<Finish>) -> Session {
        Session {
            queue,
            staged: Vec::new(),
            status_text: String::new(),
            finish,
        }
    }

    #[test]
    fn empty_clean_finish_is_success() {
        assert_eq!(
            from_session(&session(
                Vec::new(),
                Some(Finish {
                    reboot_required: false,
                    clean: true,
                }),
            )),
            ExitStatus::Success
        );
    }

    #[test]
    fn clean_success_is_zero() {
        assert_eq!(
            from_session(&session(
                vec![item(DriverInstallStatus::Success)],
                Some(Finish {
                    reboot_required: false,
                    clean: true,
                }),
            )),
            ExitStatus::Success
        );
    }

    #[test]
    fn clean_reboot_is_three() {
        assert_eq!(
            from_session(&session(
                vec![item(DriverInstallStatus::Success)],
                Some(Finish {
                    reboot_required: true,
                    clean: true,
                }),
            )),
            ExitStatus::RebootRequired
        );
    }

    #[test]
    fn reboot_halted_remaining_is_exit_three() {
        assert_eq!(
            from_session(&session(
                vec![
                    item(DriverInstallStatus::Success),
                    item(DriverInstallStatus::Failed(String::from(
                        crate::session::INSTALL_STOPPED_FOR_REBOOT
                    ))),
                ],
                Some(Finish {
                    reboot_required: true,
                    clean: true,
                }),
            )),
            ExitStatus::RebootRequired
        );
    }

    #[test]
    fn any_failure_is_one_even_if_reboot_flagged() {
        assert_eq!(
            from_session(&session(
                vec![
                    item(DriverInstallStatus::Success),
                    item(DriverInstallStatus::Failed(String::from("boom"))),
                ],
                Some(Finish {
                    reboot_required: true,
                    clean: true,
                }),
            )),
            ExitStatus::Failure
        );
    }

    #[test]
    fn unclean_finish_is_one() {
        assert_eq!(
            from_session(&session(
                vec![item(DriverInstallStatus::Queued)],
                Some(Finish {
                    reboot_required: false,
                    clean: false,
                }),
            )),
            ExitStatus::Failure
        );
    }

    #[test]
    fn missing_finish_is_one() {
        assert_eq!(
            from_session(&session(vec![item(DriverInstallStatus::Success)], None)),
            ExitStatus::Failure
        );
    }

    #[test]
    fn tui_quit_without_install_is_success() {
        assert_eq!(from_tui_session(None), ExitStatus::Success);
        assert_eq!(
            from_tui_session(Some(&session(
                vec![item(DriverInstallStatus::Queued)],
                None,
            ))),
            ExitStatus::Success
        );
    }

    #[test]
    fn tui_failed_install_session_is_exit_one() {
        assert_eq!(
            from_tui_session(Some(&session(
                vec![item(DriverInstallStatus::Failed(String::from(
                    "download failed"
                )))],
                Some(Finish {
                    reboot_required: false,
                    clean: false,
                }),
            ))),
            ExitStatus::Failure
        );
    }

    #[test]
    fn tui_reboot_required_session_is_exit_three() {
        assert_eq!(
            from_tui_session(Some(&session(
                vec![item(DriverInstallStatus::Success)],
                Some(Finish {
                    reboot_required: true,
                    clean: true,
                }),
            ))),
            ExitStatus::RebootRequired
        );
    }

    #[test]
    fn exit_status_numbers_are_stable() {
        assert_eq!(ExitStatus::Success as u8, 0);
        assert_eq!(ExitStatus::Failure as u8, 1);
        assert_eq!(ExitStatus::Usage as u8, 2);
        assert_eq!(ExitStatus::RebootRequired as u8, 3);
    }
}
