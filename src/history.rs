use std::collections::HashSet;

/// Windows Update "Drivers" category GUID.
/// `IUpdateHistoryEntry` has no `Type='Driver'` field; classification is on
/// `IUpdateHistoryEntry2::Categories`, a known driver `UpdateID`, or this
/// process's `IUpdateSession` client ID (axle-tui only installs drivers).
pub(crate) const DRIVER_CATEGORY_ID: &str = "ebfc9e0a-0498-422a-a9e9-7c40d25514f7";

/// Value passed to `IUpdateSession::SetClientApplicationID` in `wua.rs`.
pub(crate) const CLIENT_APPLICATION_ID: &str = "axle-tui";

pub const HISTORY_PAGE_SIZE: i32 = 50;
pub const HISTORY_MAX_SCAN: i32 = 200;

/// COM DATE day 0 is 1899-12-30. 1970-01-01 is 25569 days later.
const OLE_UNIX_EPOCH: i64 = 25569;
const SECONDS_PER_DAY: f64 = 86_400.0;
const SECONDS_PER_DAY_I64: i64 = 86_400;

/// One WUA history record before driver filtering and display mapping.
#[derive(Debug, Clone)]
pub struct RawHistoryEntry {
    pub ole_date: f64,
    pub title: String,
    pub result_code: i32,
    pub hresult: i32,
    pub categories: Vec<(String, String)>,
    pub update_id: String,
    pub client_app_id: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CivilTime {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoryResultTone {
    Green,
    Yellow,
    Red,
    Magenta,
    Cyan,
    Gray,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryRow {
    pub date_local: String,
    pub title: String,
    pub result: String,
    pub result_code: i32,
    pub hresult_hex: Option<String>,
}

/// `OperationResultCode` as WUA exposes it (`orc*` values 0–5).
pub fn history_result_text(result_code: i32) -> &'static str {
    match result_code {
        1 => "In progress",
        2 => "Succeeded",
        3 => "Succeeded with errors",
        4 => "Failed",
        5 => "Aborted",
        0 => "Not started",
        _ => "Unknown",
    }
}

/// Single-cell list glyph and tone. No U+FE0F (emoji presentation).
pub fn history_result_mark(result_code: i32) -> (&'static str, HistoryResultTone) {
    match result_code {
        2 => ("✔", HistoryResultTone::Green),
        3 => ("⚠", HistoryResultTone::Yellow),
        4 => ("✖", HistoryResultTone::Red),
        5 => ("⊘", HistoryResultTone::Magenta),
        1 => ("…", HistoryResultTone::Cyan),
        _ => ("·", HistoryResultTone::Gray),
    }
}

pub const HISTORY_RESULT_LEGEND: &str = "✔ ok  ⚠ errors  ✖ failed  ⊘ aborted";

/// Keep driver history only: Drivers category GUID or a category name that
/// contains `driver` (ASCII, case-insensitive). Title heuristics are not used.
pub fn is_driver_history(categories: &[(String, String)]) -> bool {
    categories.iter().any(|(name, id)| {
        id.eq_ignore_ascii_case(DRIVER_CATEGORY_ID) || name.to_ascii_lowercase().contains("driver")
    })
}

/// Category match, this client's `ClientApplicationID`, or a known driver `UpdateID`.
pub fn is_driver_history_entry(
    entry: &RawHistoryEntry,
    known_driver_ids: &HashSet<String>,
) -> bool {
    if is_driver_history(&entry.categories) {
        return true;
    }
    if entry.client_app_id == CLIENT_APPLICATION_ID {
        return true;
    }
    !entry.update_id.is_empty() && known_driver_ids.contains(&entry.update_id)
}

pub fn format_history_line(row: &HistoryRow) -> String {
    let (glyph, _) = history_result_mark(row.result_code);
    match &row.hresult_hex {
        Some(hr) => format!("{}  {}  {}  {}", row.date_local, glyph, hr, row.title),
        None => format!("{}  {}  {}", row.date_local, glyph, row.title),
    }
}

pub fn format_civil(civil: CivilTime) -> String {
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        civil.year, civil.month, civil.day, civil.hour, civil.minute, civil.second
    )
}

/// OLE DATE as UTC civil time, then shift by a fixed offset (seconds east of UTC).
pub fn format_ole_with_offset(ole: f64, offset_seconds: i32) -> Option<String> {
    let utc = ole_to_unix_seconds(ole)?;
    let local = utc.checked_add(i64::from(offset_seconds))?;
    Some(format_civil(unix_seconds_to_civil(local)?))
}

pub fn format_ole_utc_suffix(ole: f64) -> Option<String> {
    format_ole_with_offset(ole, 0).map(|stamp| format!("{stamp} UTC"))
}

/// Filter drivers, map to rows, sort newest-first by OLE DATE.
pub fn history_rows(
    entries: impl IntoIterator<Item = RawHistoryEntry>,
    known_driver_ids: &HashSet<String>,
) -> Vec<HistoryRow> {
    history_rows_formatted(entries, known_driver_ids, |ole| {
        format_ole_with_offset(ole, 0).unwrap_or_else(|| String::from("unknown"))
    })
}

pub fn history_rows_formatted(
    entries: impl IntoIterator<Item = RawHistoryEntry>,
    known_driver_ids: &HashSet<String>,
    format_date: impl Fn(f64) -> String,
) -> Vec<HistoryRow> {
    let mut items: Vec<(f64, HistoryRow)> = entries
        .into_iter()
        .filter(|entry| is_driver_history_entry(entry, known_driver_ids))
        .map(|entry| {
            let failed = entry.result_code == 4;
            let row = HistoryRow {
                date_local: format_date(entry.ole_date),
                title: entry.title,
                result: history_result_text(entry.result_code).to_string(),
                result_code: entry.result_code,
                hresult_hex: failed.then(|| format!("0x{:08X}", entry.hresult as u32)),
            };
            (entry.ole_date, row)
        })
        .collect();
    items.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    items.into_iter().map(|(_, row)| row).collect()
}

pub fn ole_to_unix_seconds(ole: f64) -> Option<i64> {
    if !ole.is_finite() || ole < 0.0 {
        return None;
    }
    let mut day = ole.trunc() as i64;
    let mut day_seconds = (ole.fract() * SECONDS_PER_DAY).round() as i64;
    if day_seconds >= SECONDS_PER_DAY_I64 {
        day += 1;
        day_seconds = 0;
    }
    if day_seconds < 0 {
        return None;
    }
    let unix_days = day.checked_sub(OLE_UNIX_EPOCH)?;
    unix_days
        .checked_mul(SECONDS_PER_DAY_I64)?
        .checked_add(day_seconds)
}

fn unix_seconds_to_civil(secs: i64) -> Option<CivilTime> {
    let day = secs.div_euclid(SECONDS_PER_DAY_I64);
    let day_seconds = secs.rem_euclid(SECONDS_PER_DAY_I64);
    let (year, month, mday) = civil_from_unix_days(day)?;
    Some(CivilTime {
        year,
        month,
        day: mday,
        hour: (day_seconds / 3600) as u32,
        minute: ((day_seconds % 3600) / 60) as u32,
        second: (day_seconds % 60) as u32,
    })
}

/// Howard Hinnant `civil_from_days` for days since 1970-01-01.
fn civil_from_unix_days(z: i64) -> Option<(i32, u32, u32)> {
    let z = z.checked_add(719_468)?;
    let era = if z >= 0 { z } else { z.checked_sub(146_096)? }.div_euclid(146_097);
    let doe = u64::try_from(z - era * 146_097).ok()?;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = i64::try_from(yoe).ok()?.checked_add(era * 400)?;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    let year = i32::try_from(y).ok()?;
    let month = u32::try_from(m).ok()?;
    let mday = u32::try_from(d).ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&mday) {
        return None;
    }
    Some((year, month, mday))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(
        ole: f64,
        title: &str,
        code: i32,
        hr: i32,
        categories: Vec<(String, String)>,
        update_id: &str,
    ) -> RawHistoryEntry {
        RawHistoryEntry {
            ole_date: ole,
            title: title.to_string(),
            result_code: code,
            hresult: hr,
            categories,
            update_id: update_id.to_ascii_lowercase(),
            client_app_id: String::new(),
        }
    }

    fn raw_client(
        ole: f64,
        title: &str,
        code: i32,
        hr: i32,
        categories: Vec<(String, String)>,
        update_id: &str,
        client_app_id: &str,
    ) -> RawHistoryEntry {
        let mut entry = raw(ole, title, code, hr, categories, update_id);
        entry.client_app_id = client_app_id.to_string();
        entry
    }

    fn drivers_cat() -> Vec<(String, String)> {
        vec![("Drivers".to_string(), DRIVER_CATEGORY_ID.to_string())]
    }

    fn none_known() -> HashSet<String> {
        HashSet::new()
    }

    #[test]
    fn result_text_matches_orc_labels() {
        assert_eq!(history_result_text(0), "Not started");
        assert_eq!(history_result_text(1), "In progress");
        assert_eq!(history_result_text(2), "Succeeded");
        assert_eq!(history_result_text(3), "Succeeded with errors");
        assert_eq!(history_result_text(4), "Failed");
        assert_eq!(history_result_text(5), "Aborted");
        assert_eq!(history_result_text(99), "Unknown");
    }

    #[test]
    fn result_mark_is_single_cell_text_glyph() {
        let cases = [
            (2, "✔", HistoryResultTone::Green),
            (3, "⚠", HistoryResultTone::Yellow),
            (4, "✖", HistoryResultTone::Red),
            (5, "⊘", HistoryResultTone::Magenta),
            (1, "…", HistoryResultTone::Cyan),
            (0, "·", HistoryResultTone::Gray),
            (99, "·", HistoryResultTone::Gray),
        ];
        for (code, glyph, tone) in cases {
            let (got, got_tone) = history_result_mark(code);
            assert_eq!(got, glyph);
            assert_eq!(got_tone, tone);
            assert_eq!(got.chars().count(), 1);
            assert!(!got.contains('\u{fe0f}'));
        }
        assert!(HISTORY_RESULT_LEGEND.contains("✔ ok"));
        assert!(HISTORY_RESULT_LEGEND.contains("✖ failed"));
    }

    #[test]
    fn driver_filter_uses_category_id_or_name_not_title() {
        assert!(is_driver_history(&drivers_cat()));
        assert!(is_driver_history(&[(
            "Other".into(),
            "EBfc9e0a-0498-422a-a9e9-7c40d25514f7".into(),
        )]));
        assert!(is_driver_history(&[(
            "Device Drivers".into(),
            "other".into()
        )]));
        assert!(!is_driver_history(&[(
            "Security Updates".into(),
            "other".into()
        )]));
        assert!(!is_driver_history(&[]));
        let rows = history_rows(
            [
                raw(25569.0, "Intel driver in title only", 2, 0, vec![], ""),
                raw(
                    25569.0,
                    "Security",
                    2,
                    0,
                    vec![("Security".into(), "x".into())],
                    "",
                ),
            ],
            &none_known(),
        );
        assert!(rows.is_empty());
    }

    #[test]
    fn empty_categories_kept_when_update_id_is_known_driver() {
        let mut known = HashSet::new();
        known.insert("aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee".into());
        let rows = history_rows(
            [raw(
                25569.0,
                "SteelSeries ApS SoftwareComponent Driver Update (1.3.3.0)",
                2,
                0,
                vec![],
                "AAAAAAAA-BBBB-CCCC-DDDD-EEEEEEEEEEEE",
            )],
            &known,
        );
        assert_eq!(rows.len(), 1);
        assert_eq!(
            rows[0].title,
            "SteelSeries ApS SoftwareComponent Driver Update (1.3.3.0)"
        );
    }

    #[test]
    fn empty_categories_dropped_when_update_id_is_unknown() {
        let mut known = HashSet::new();
        known.insert("11111111-2222-3333-4444-555555555555".into());
        let rows = history_rows(
            [raw(
                25569.0,
                "Microsoft Defender Antivirus",
                2,
                0,
                vec![],
                "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee",
            )],
            &known,
        );
        assert!(rows.is_empty());
    }

    #[test]
    fn empty_categories_kept_when_client_app_id_is_ours() {
        let rows = history_rows(
            [raw_client(
                25569.0,
                "SteelSeries ApS SoftwareComponent Driver Update (1.3.3.0)",
                2,
                0,
                vec![],
                "bdd18d26-79f3-46b1-a3cc-4cca0c4da473",
                CLIENT_APPLICATION_ID,
            )],
            &none_known(),
        );
        assert_eq!(rows.len(), 1);
        assert_eq!(
            rows[0].title,
            "SteelSeries ApS SoftwareComponent Driver Update (1.3.3.0)"
        );
    }

    #[test]
    fn empty_categories_dropped_when_client_app_id_is_other() {
        let rows = history_rows(
            [raw_client(
                25569.0,
                "9NRZT3Q9R3DL-Microsoft.WindowsAppRuntime.2",
                2,
                0,
                vec![],
                "",
                "Acquisition;setup-StartProductInstallWithOptionsAsync",
            )],
            &none_known(),
        );
        assert!(rows.is_empty());
    }

    #[test]
    fn category_match_kept_without_known_update_id() {
        let rows = history_rows(
            [raw(
                25569.0,
                "Lenovo System Driver Update (15.11.30.17)",
                2,
                0,
                drivers_cat(),
                "not-in-catalog",
            )],
            &none_known(),
        );
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].title, "Lenovo System Driver Update (15.11.30.17)");
    }

    #[test]
    fn maps_failed_hresult_and_sorts_newest_first() {
        let rows = history_rows(
            [
                raw(25569.0, "older", 2, 0, drivers_cat(), ""),
                raw(
                    25570.5,
                    "newer failed",
                    4,
                    0x8007_0005u32 as i32,
                    vec![("Drivers".into(), "not-the-guid".into())],
                    "",
                ),
                raw(
                    25569.25,
                    "skipped os",
                    2,
                    0,
                    vec![("Windows".into(), "x".into())],
                    "",
                ),
            ],
            &none_known(),
        );
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].title, "newer failed");
        assert_eq!(rows[0].date_local, "1970-01-02 12:00:00");
        assert_eq!(rows[0].result, "Failed");
        assert_eq!(rows[0].hresult_hex.as_deref(), Some("0x80070005"));
        assert_eq!(rows[1].title, "older");
        assert_eq!(rows[1].date_local, "1970-01-01 00:00:00");
        assert_eq!(rows[1].result, "Succeeded");
        assert_eq!(rows[1].hresult_hex, None);
        assert_eq!(
            format_history_line(&rows[0]),
            "1970-01-02 12:00:00  ✖  0x80070005  newer failed"
        );
        assert_eq!(
            format_history_line(&rows[1]),
            "1970-01-01 00:00:00  ✔  older"
        );
    }

    #[test]
    fn ole_epoch_offset_and_invalid_dates() {
        assert_eq!(
            format_ole_with_offset(25569.0, 0).as_deref(),
            Some("1970-01-01 00:00:00")
        );
        assert_eq!(
            format_ole_with_offset(44927.0, 0).as_deref(),
            Some("2023-01-01 00:00:00")
        );
        let ole_0458 = 25569.0 + (4.0 * 3600.0 + 58.0 * 60.0) / SECONDS_PER_DAY;
        assert_eq!(
            format_ole_with_offset(ole_0458, 5 * 3600).as_deref(),
            Some("1970-01-01 09:58:00")
        );
        assert_eq!(
            format_ole_utc_suffix(ole_0458).as_deref(),
            Some("1970-01-01 04:58:00 UTC")
        );
        assert_eq!(format_ole_with_offset(f64::NAN, 0), None);
        assert_eq!(format_ole_with_offset(-1.0, 0), None);
        let rows = history_rows(
            [raw(f64::INFINITY, "bad date", 2, 0, drivers_cat(), "")],
            &none_known(),
        );
        assert_eq!(rows[0].date_local, "unknown");
    }
}
