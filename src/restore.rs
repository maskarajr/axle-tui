//! One System Restore point per install session.
//!
//! `windows` 0.62.2 exposes `SRSetRestorePointW` in `Win32::System::Restore`
//! (`BEGIN_SYSTEM_CHANGE`, `END_SYSTEM_CHANGE`, `DEVICE_DRIVER_INSTALL`,
//! `CANCELLED_OPERATION`). WMI `SystemRestore.CreateRestorePoint` is not in
//! that crate surface without a separate WMI COM stack, so this module calls
//! `SRSetRestorePointW` from `SrClient.dll` via `LoadLibraryW`/`GetProcAddress`
//! (Microsoft's documented load path) using those typed structs.

use windows::{
    Win32::{
        Foundation::{ERROR_SERVICE_DISABLED, ERROR_SUCCESS, WIN32_ERROR},
        System::{
            LibraryLoader::{GetProcAddress, LoadLibraryW},
            Restore::{
                BEGIN_SYSTEM_CHANGE, CANCELLED_OPERATION, DEVICE_DRIVER_INSTALL, END_SYSTEM_CHANGE,
                RESTOREPOINTINFOW, STATEMGRSTATUS,
            },
        },
    },
    core::{BOOL, s, w},
};

pub const RESTORE_DESCRIPTION: &str = "axle-tui: before driver install";

type SrSetRestorePointW =
    unsafe extern "system" fn(*const RESTOREPOINTINFOW, *mut STATEMGRSTATUS) -> BOOL;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RestoreBegin {
    Created {
        sequence: i64,
    },
    Skipped {
        sequence: Option<i64>,
        message: String,
    },
    Failed {
        message: String,
    },
}

pub trait RestorePointApi {
    fn begin(&self) -> RestoreBegin;
    fn end(&self, sequence: i64, cancel: bool);
}

pub struct SrClientRestore;

impl RestorePointApi for SrClientRestore {
    fn begin(&self) -> RestoreBegin {
        set_restore_point(BEGIN_SYSTEM_CHANGE, DEVICE_DRIVER_INSTALL, 0, false)
    }

    fn end(&self, sequence: i64, cancel: bool) {
        let restore_type = if cancel {
            CANCELLED_OPERATION
        } else {
            DEVICE_DRIVER_INSTALL
        };
        let _ = set_restore_point(END_SYSTEM_CHANGE, restore_type, sequence, true);
    }
}

pub struct RestoreGuard<'a> {
    api: Option<&'a dyn RestorePointApi>,
    begin: Option<RestoreBegin>,
}

impl<'a> RestoreGuard<'a> {
    pub fn start(api: Option<&'a dyn RestorePointApi>) -> Self {
        Self {
            begin: api.map(RestorePointApi::begin),
            api,
        }
    }

    pub fn note(&self) -> Option<&RestoreBegin> {
        self.begin.as_ref()
    }

    pub fn finish(mut self, aborted: bool) {
        self.complete(aborted);
    }

    fn complete(&mut self, aborted: bool) {
        if let (Some(api), Some(RestoreBegin::Created { sequence })) = (self.api, self.begin.take())
        {
            api.end(sequence, aborted);
        }
    }
}

impl Drop for RestoreGuard<'_> {
    fn drop(&mut self) {
        self.complete(true);
    }
}

fn set_restore_point(
    event_type: windows::Win32::System::Restore::RESTOREPOINTINFO_EVENT_TYPE,
    restore_type: windows::Win32::System::Restore::RESTOREPOINTINFO_TYPE,
    sequence: i64,
    closing: bool,
) -> RestoreBegin {
    let Some(sr_set) = load_sr_set_restore_point() else {
        return RestoreBegin::Failed {
            message: String::from("System Restore is unsupported (SrClient.dll)"),
        };
    };

    let mut info = RESTOREPOINTINFOW::default();
    unsafe {
        std::ptr::addr_of_mut!(info.dwEventType).write_unaligned(event_type);
        std::ptr::addr_of_mut!(info.dwRestorePtType).write_unaligned(restore_type);
        std::ptr::addr_of_mut!(info.llSequenceNumber).write_unaligned(sequence);
    }
    write_description(&mut info, RESTORE_DESCRIPTION);

    let mut status = STATEMGRSTATUS::default();
    let ok = unsafe { sr_set(&info, &mut status) }.as_bool();
    let nstatus = unsafe { std::ptr::addr_of!(status.nStatus).read_unaligned() };
    let returned_sequence = unsafe { std::ptr::addr_of!(status.llSequenceNumber).read_unaligned() };

    if closing {
        return RestoreBegin::Created {
            sequence: returned_sequence,
        };
    }

    classify_begin(ok, nstatus, returned_sequence)
}

fn classify_begin(ok: bool, nstatus: WIN32_ERROR, sequence: i64) -> RestoreBegin {
    if nstatus == ERROR_SERVICE_DISABLED {
        return RestoreBegin::Skipped {
            sequence: None,
            message: String::from("System Restore is disabled"),
        };
    }
    if !ok && nstatus == ERROR_SUCCESS {
        let sequence = (sequence != 0).then_some(sequence);
        return RestoreBegin::Skipped {
            sequence,
            message: String::from(
                "System Restore skipped a new restore point (24h frequency throttle)",
            ),
        };
    }
    if ok && nstatus == ERROR_SUCCESS {
        return RestoreBegin::Created { sequence };
    }
    RestoreBegin::Failed {
        message: format!("System Restore point failed (status {})", nstatus.0),
    }
}

fn load_sr_set_restore_point() -> Option<SrSetRestorePointW> {
    unsafe {
        let lib = LoadLibraryW(w!("SrClient.dll")).ok()?;
        let proc = GetProcAddress(lib, s!("SRSetRestorePointW"))?;
        Some(std::mem::transmute::<
            unsafe extern "system" fn() -> isize,
            SrSetRestorePointW,
        >(proc))
    }
}

fn write_description(info: &mut RESTOREPOINTINFOW, text: &str) {
    let mut units = [0u16; 256];
    for (slot, unit) in units.iter_mut().zip(text.encode_utf16()).take(255) {
        *slot = unit;
    }
    unsafe {
        std::ptr::addr_of_mut!(info.szDescription).write_unaligned(units);
    }
}

#[cfg(test)]
mod tests {
    use super::{RestoreBegin, RestoreGuard, RestorePointApi, classify_begin};
    use std::cell::Cell;
    use windows::Win32::Foundation::{ERROR_SERVICE_DISABLED, ERROR_SUCCESS, WIN32_ERROR};

    struct MockRestore {
        begin: RestoreBegin,
        begins: Cell<usize>,
        ends: Cell<usize>,
        last_cancel: Cell<Option<bool>>,
        last_sequence: Cell<Option<i64>>,
    }

    impl RestorePointApi for MockRestore {
        fn begin(&self) -> RestoreBegin {
            self.begins.set(self.begins.get() + 1);
            self.begin.clone()
        }

        fn end(&self, sequence: i64, cancel: bool) {
            self.ends.set(self.ends.get() + 1);
            self.last_sequence.set(Some(sequence));
            self.last_cancel.set(Some(cancel));
        }
    }

    fn mock(begin: RestoreBegin) -> MockRestore {
        MockRestore {
            begin,
            begins: Cell::new(0),
            ends: Cell::new(0),
            last_cancel: Cell::new(None),
            last_sequence: Cell::new(None),
        }
    }

    #[test]
    fn one_begin_per_session_then_end_on_success() {
        let api = mock(RestoreBegin::Created { sequence: 42 });
        let guard = RestoreGuard::start(Some(&api));
        assert_eq!(api.begins.get(), 1);
        guard.finish(false);
        assert_eq!(api.ends.get(), 1);
        assert_eq!(api.last_sequence.get(), Some(42));
        assert_eq!(api.last_cancel.get(), Some(false));
    }

    #[test]
    fn failed_begin_warns_and_does_not_block_or_end() {
        let api = mock(RestoreBegin::Failed {
            message: String::from("System Restore is disabled"),
        });
        let guard = RestoreGuard::start(Some(&api));
        let warning = match guard.note() {
            Some(RestoreBegin::Failed { message }) => message.clone(),
            other => panic!("expected failed begin, got {other:?}"),
        };
        assert!(warning.contains("disabled"));
        guard.finish(false);
        assert_eq!(api.begins.get(), 1);
        assert_eq!(api.ends.get(), 0);
    }

    #[test]
    fn skipped_throttle_is_warning_not_end() {
        let api = mock(RestoreBegin::Skipped {
            sequence: Some(7),
            message: String::from(
                "System Restore skipped a new restore point (24h frequency throttle)",
            ),
        });
        let guard = RestoreGuard::start(Some(&api));
        assert!(matches!(
            guard.note(),
            Some(RestoreBegin::Skipped {
                sequence: Some(7),
                ..
            })
        ));
        guard.finish(false);
        assert_eq!(api.ends.get(), 0);
    }

    #[test]
    fn abort_cancels_created_restore_point() {
        let api = mock(RestoreBegin::Created { sequence: 3 });
        let guard = RestoreGuard::start(Some(&api));
        guard.finish(true);
        assert_eq!(api.last_cancel.get(), Some(true));
    }

    #[test]
    fn no_api_skips_win32() {
        let guard = RestoreGuard::start(None);
        assert!(guard.note().is_none());
        guard.finish(false);
    }

    #[test]
    fn classify_false_success_is_throttled_warning() {
        let result = classify_begin(false, ERROR_SUCCESS, 11);
        assert_eq!(
            result,
            RestoreBegin::Skipped {
                sequence: Some(11),
                message: String::from(
                    "System Restore skipped a new restore point (24h frequency throttle)"
                ),
            }
        );
    }

    #[test]
    fn classify_service_disabled_is_skipped() {
        let result = classify_begin(false, ERROR_SERVICE_DISABLED, 0);
        assert!(matches!(
            result,
            RestoreBegin::Skipped { sequence: None, .. }
        ));
    }

    #[test]
    fn classify_true_success_is_created() {
        assert_eq!(
            classify_begin(true, ERROR_SUCCESS, 99),
            RestoreBegin::Created { sequence: 99 }
        );
    }

    #[test]
    fn classify_other_failure_is_failed() {
        let result = classify_begin(false, WIN32_ERROR(5), 0);
        assert!(matches!(result, RestoreBegin::Failed { .. }));
    }
}
