/// Windows Update "Drivers" category GUID.
/// `IUpdateHistoryEntry` has no `Type='Driver'` field; classification is on
/// `IUpdateHistoryEntry2::Categories`.
pub(crate) const DRIVER_CATEGORY_ID: &str = "ebfc9e0a-0498-422a-a9e9-7c40d25514f7";

pub const HISTORY_PAGE_SIZE: i32 = 50;

/// COM DATE day 0 is 1899-12-30. 1970-01-01 is 25569 days later.
const OLE_UNIX_EPOCH: i64 = 25569;
const SECONDS_PER_DAY: f64 = 86_400.0;

/// One WUA history record before driver filtering and display mapping.
#[derive(Debug, Clone)]
pub struct RawHistoryEntry {
    pub ole_date: f64,
    pub title: String,
    pub result_code: i32,
    pub hresult: i32,
    pub categories: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryRow {
    pub date_local: String,
    pub title: String,
    pub result: String,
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

/// Keep driver history only: Drivers category GUID or a category name that
/// contains `driver` (ASCII, case-insensitive). Title heuristics are not used.
pub fn is_driver_history(categories: &[(String, String)]) -> bool {
    categories.iter().any(|(name, id)| {
        id.eq_ignore_ascii_case(DRIVER_CATEGORY_ID) || name.to_ascii_lowercase().contains("driver")
    })
}

pub fn format_history_line(row: &HistoryRow) -> String {
    match &row.hresult_hex {
        Some(hr) => format!("{}  {}  {}  {}", row.date_local, row.result, hr, row.title),
        None => format!("{}  {}  {}", row.date_local, row.result, row.title),
    }
}

/// Filter drivers, map to rows, sort newest-first by OLE DATE.
pub fn history_rows(entries: impl IntoIterator<Item = RawHistoryEntry>) -> Vec<HistoryRow> {
    let mut items: Vec<(f64, HistoryRow)> = entries
        .into_iter()
        .filter(|entry| is_driver_history(&entry.categories))
        .map(|entry| {
            let failed = entry.result_code == 4;
            let row = HistoryRow {
                date_local: format_ole_local(entry.ole_date)
                    .unwrap_or_else(|| String::from("unknown")),
                title: entry.title,
                result: history_result_text(entry.result_code).to_string(),
                hresult_hex: failed.then(|| format!("0x{:08X}", entry.hresult as u32)),
            };
            (entry.ole_date, row)
        })
        .collect();
    items.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    items.into_iter().map(|(_, row)| row).collect()
}

fn format_ole_local(ole: f64) -> Option<String> {
    if !ole.is_finite() || ole < 0.0 {
        return None;
    }
    let mut day = ole.trunc() as i64;
    let mut day_seconds = (ole.fract() * SECONDS_PER_DAY).round() as i64;
    if day_seconds >= 86_400 {
        day += 1;
        day_seconds = 0;
    }
    if day_seconds < 0 {
        return None;
    }
    let hour = (day_seconds / 3600) as u32;
    let minute = ((day_seconds % 3600) / 60) as u32;
    let second = (day_seconds % 60) as u32;
    let unix_days = day.checked_sub(OLE_UNIX_EPOCH)?;
    let (year, month, mday) = civil_from_unix_days(unix_days)?;
    Some(format!(
        "{year:04}-{month:02}-{mday:02} {hour:02}:{minute:02}:{second:02}"
    ))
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
    ) -> RawHistoryEntry {
        RawHistoryEntry {
            ole_date: ole,
            title: title.to_string(),
            result_code: code,
            hresult: hr,
            categories,
        }
    }

    fn drivers_cat() -> Vec<(String, String)> {
        vec![("Drivers".to_string(), DRIVER_CATEGORY_ID.to_string())]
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
        let rows = history_rows([
            raw(25569.0, "Intel driver in title only", 2, 0, vec![]),
            raw(25569.0, "Security", 2, 0, vec![(
                "Security".into(),
                "x".into(),
            )]),
        ]);
        assert!(rows.is_empty());
    }

    #[test]
    fn maps_failed_hresult_and_sorts_newest_first() {
        let rows = history_rows([
            raw(25569.0, "older", 2, 0, drivers_cat()),
            raw(25570.5, "newer failed", 4, 0x8007_0005u32 as i32, vec![(
                "Drivers".into(),
                "not-the-guid".into(),
            )]),
            raw(25569.25, "skipped os", 2, 0, vec![(
                "Windows".into(),
                "x".into(),
            )]),
        ]);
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
            "1970-01-02 12:00:00  Failed  0x80070005  newer failed"
        );
    }

    #[test]
    fn ole_epoch_and_invalid_dates() {
        assert_eq!(
            format_ole_local(25569.0).as_deref(),
            Some("1970-01-01 00:00:00")
        );
        assert_eq!(
            format_ole_local(44927.0).as_deref(),
            Some("2023-01-01 00:00:00")
        );
        assert_eq!(format_ole_local(f64::NAN), None);
        assert_eq!(format_ole_local(-1.0), None);
        let rows = history_rows([raw(f64::INFINITY, "bad date", 2, 0, drivers_cat())]);
        assert_eq!(rows[0].date_local, "unknown");
    }
}
