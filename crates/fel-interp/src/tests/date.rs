//! Date builtins.

use super::run_capture;
use crate::date;

#[test]
fn date_format_fixed_timestamp_utc() {
    use date::format;
    // 1735689600 = 2025-01-01 00:00:00 UTC
    assert_eq!(format(1735689600, "Y-m-d"), "2025-01-01");
    assert_eq!(format(1735689600, "Y-m-d H:i:s"), "2025-01-01 00:00:00");
    // 1735776123 = 2025-01-02 00:02:03 UTC
    assert_eq!(format(1735776123, "H:i:s"), "00:02:03");
    assert_eq!(format(1735776123, "Y-m-d"), "2025-01-02");
}

#[test]
fn date_add_diff_parse() {
    use date::{add, diff, parse};
    assert_eq!(add(1000, 86400), 87400);
    assert_eq!(diff(1000, 5000), 4000);
    assert_eq!(diff(5000, 1000), 4000);
    assert_eq!(parse("2025-01-01 00:00:00"), 1735689600);
    assert_eq!(parse("2025-01-01"), 1735689600);
    assert_eq!(parse("garbage"), 0);
}

#[test]
fn date_builtins_via_interpreter() {
    // date_format is a registered builtin
    assert_eq!(
        run_capture("display(date_format(1735689600, \"Y-m-d\"));"),
        "2025-01-01\n"
    );
    assert_eq!(run_capture("display(date_add(1000, 1));"), "1001\n");
}
