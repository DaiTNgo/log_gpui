//! The rules behind the Sources panel, the TIMESTAMP cell, the status bar's
//! Live text and the Terminal's Device in a Live Log Space of several Devices
//! (`multi-device-live-space`, tasks 4.1 to 4.4). They are plain functions
//! (`log_nsh::live_sources`): no window is made.

use log_nsh::live_sources::*;

fn taken(v: &[(&str, &str)]) -> Vec<(String, String)> {
    v.iter().map(|(n, d)| (n.to_string(), d.to_string())).collect()
}

fn names(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

// ---- 4.1: the name a file gets ---------------------------------------------------

#[test]
fn a_free_name_is_kept() {
    assert_eq!(suggest_name("app.log", "prod-1", &taken(&[("db.log", "prod-1")])), "app.log");
    assert_eq!(suggest_name("app.log", "prod-1", &[]), "app.log");
}

#[test]
fn a_name_another_device_has_gets_the_device_after_an_at() {
    assert_eq!(suggest_name("app.log", "prod-2", &taken(&[("app.log", "prod-1")])), "app.log@prod-2");
    // A file of this computer is a place like any other.
    assert_eq!(suggest_name("app.log", "This Mac", &taken(&[("app.log", "prod-1")])), "app.log@This Mac");
}

#[test]
fn a_name_the_same_device_has_gets_a_number() {
    assert_eq!(suggest_name("app.log", "prod-1", &taken(&[("app.log", "prod-1")])), "app 2.log");
    assert_eq!(suggest_name("app.log", "prod-1", &taken(&[("app.log", "prod-1"), ("app 2.log", "prod-1")])), "app 3.log");
    // The same Device wins over another Device having it too.
    assert_eq!(suggest_name("app.log", "prod-1", &taken(&[("app.log", "prod-2"), ("app.log@prod-2", "prod-2"), ("app.log", "prod-1")])), "app 2.log");
}

#[test]
fn the_device_name_is_taken_too_then_a_number_follows_it() {
    let t = taken(&[("app.log", "prod-1"), ("app.log@prod-2", "prod-2")]);
    assert_eq!(suggest_name("app.log", "prod-2", &t), "app.log@prod-2 2");
}

#[test]
fn devices_are_listed_once_in_order() {
    assert_eq!(distinct(&names(&["prod-2", "This Mac", "prod-2", "prod-1", "This Mac"])), names(&["prod-2", "This Mac", "prod-1"]));
}

// ---- 4.3: the status bar ---------------------------------------------------------

#[test]
fn one_or_two_devices_are_named_in_the_live_text() {
    assert_eq!(live_text(&names(&["prod-2"]), 2, 2), "Live · prod-2");
    assert_eq!(live_text(&names(&["prod-1", "prod-2", "prod-1"]), 3, 3), "Live · prod-1, prod-2");
}

#[test]
fn local_files_count_as_this_computer() {
    assert_eq!(live_text(&names(&["this computer", "prod-1"]), 2, 2), "Live · this computer, prod-1");
    assert_eq!(live_text(&names(&["This Mac", "prod-1", "This Mac"]), 3, 3), "Live · This Mac, prod-1");
}

#[test]
fn more_than_two_devices_say_how_many() {
    assert_eq!(live_text(&names(&["prod-1", "prod-2", "prod-3"]), 3, 3), "Live · 3 Devices");
    assert_eq!(live_text(&names(&["prod-1", "prod-2", "This Mac"]), 3, 3), "Live · 3 Devices");
    assert_eq!(devices_text(&names(&["a", "b", "c", "d"])), "4 Devices");
}

#[test]
fn files_not_live_are_counted_after_the_devices() {
    assert_eq!(live_text(&names(&["prod-1", "prod-2"]), 3, 4), "Live · prod-1, prod-2 · 3/4");
}

// ---- 4.2: the Sources button and the offset --------------------------------------

#[test]
fn the_button_counts_only_while_a_source_is_unticked() {
    assert_eq!(sources_count_text(3, 3), None);
    assert_eq!(sources_count_text(2, 3).as_deref(), Some("2 of 3"));
    assert_eq!(sources_count_text(0, 3).as_deref(), Some("0 of 3"));
}

#[test]
fn a_press_moves_the_offset_one_step_within_an_hour() {
    assert_eq!(step_offset(0, true), 100);
    assert_eq!(step_offset(0, false), -100);
    assert_eq!(step_offset(1_100, true), 1_200);
    assert_eq!(step_offset(MAX_MS, true), MAX_MS);
    assert_eq!(step_offset(-MAX_MS, false), -MAX_MS);
}

#[test]
fn an_offset_reads_in_seconds_with_its_sign() {
    assert_eq!(offset_text(1_200), "+1.20s");
    assert_eq!(offset_text(-300), "-0.30s");
    assert_eq!(offset_text(0), "0.00s");
    assert_eq!(offset_text(-3_600_000), "-3600.00s");
    assert_eq!(offset_suffix(0), None);
    assert_eq!(offset_suffix(100).as_deref(), Some("+0.10s"));
}

// ---- 4.3: the TIMESTAMP cell -----------------------------------------------------

#[test]
fn the_cell_shows_the_adjusted_time_and_the_offset() {
    assert_eq!(shown_time("10:42:05.980", 1_200).as_deref(), Some("10:42:07.180 +1.20s"));
    assert_eq!(shown_time("10:42:05.980", -300).as_deref(), Some("10:42:05.680 -0.30s"));
}

#[test]
fn no_offset_leaves_the_cell_as_written() {
    assert_eq!(shown_time("10:42:05.980", 0), None);
}

#[test]
fn a_time_without_a_fraction_gets_milliseconds_only_when_the_offset_has_some() {
    assert_eq!(shown_time("10:42:05", 2_000).as_deref(), Some("10:42:07 +2.00s"));
    assert_eq!(shown_time("10:42:05", 1_200).as_deref(), Some("10:42:06.200 +1.20s"));
}

#[test]
fn a_date_goes_with_the_day_the_offset_crosses() {
    assert_eq!(shown_time("2026-12-31 23:59:59.500", 1_000).as_deref(), Some("2027-01-01 00:00:00.500 +1.00s"));
    assert_eq!(shown_time("2026-03-01T00:00:00.100", -200).as_deref(), Some("2026-02-28T23:59:59.900 -0.20s"));
}

#[test]
fn a_text_with_no_time_keeps_its_words_and_gets_the_offset() {
    assert_eq!(shown_time("n/a", 500).as_deref(), Some("n/a +0.50s"));
    assert_eq!(shift_time("n/a", 500), None);
}

#[test]
fn the_suffix_room_fits_the_longest_offset() {
    // " +3600.00s" is 10 characters.
    assert!(SUFFIX_CHARS >= format!(" {}", offset_text(MAX_MS)).chars().count());
}

// ---- 4.4: the Terminal's Device --------------------------------------------------

#[test]
fn a_space_of_local_files_has_no_terminal() {
    assert_eq!(terminal_pick(&[], None, None), TermPick::NoTerminal);
    assert_eq!(terminal_pick(&[], Some("This Mac"), None), TermPick::NoTerminal);
}

#[test]
fn one_device_runs_without_asking_even_beside_local_files() {
    let remote = names(&["prod-1"]);
    assert_eq!(terminal_pick(&remote, None, None), TermPick::Run("prod-1".into()));
    // A row of a local file selected: still prod-1, the only Device a Terminal has.
    assert_eq!(terminal_pick(&remote, Some("This Mac"), None), TermPick::Run("prod-1".into()));
}

#[test]
fn several_devices_and_no_selection_ask_which_never_this_computer() {
    let remote = names(&["prod-1", "prod-2"]);
    assert_eq!(terminal_pick(&remote, None, None), TermPick::Ask(names(&["prod-1", "prod-2"])));
    // A selected row of a local file decides nothing: the Terminal asks.
    assert_eq!(terminal_pick(&remote, Some("This Mac"), None), TermPick::Ask(names(&["prod-1", "prod-2"])));
}

#[test]
fn the_selected_row_decides_the_device() {
    let remote = names(&["prod-1", "prod-2"]);
    assert_eq!(terminal_pick(&remote, Some("prod-2"), None), TermPick::Run("prod-2".into()));
    // Over what was chosen before.
    assert_eq!(terminal_pick(&remote, Some("prod-1"), Some("prod-2")), TermPick::Run("prod-1".into()));
}

#[test]
fn the_choice_is_kept_while_no_row_of_another_device_is_selected() {
    let remote = names(&["prod-1", "prod-2"]);
    assert_eq!(terminal_pick(&remote, None, Some("prod-2")), TermPick::Run("prod-2".into()));
    assert_eq!(terminal_pick(&remote, Some("This Mac"), Some("prod-2")), TermPick::Run("prod-2".into()));
    // A choice for a Device the space no longer follows is not one.
    assert_eq!(terminal_pick(&remote, None, Some("prod-9")), TermPick::Ask(names(&["prod-1", "prod-2"])));
}

#[test]
fn the_choice_is_forgotten_when_a_row_of_another_device_is_selected() {
    let remote = names(&["prod-1", "prod-2"]);
    assert_eq!(remembered_after(&remote, Some("prod-1"), Some("prod-2")), None);
    // No row, a row of a local file, or one of the chosen Device: it stays.
    assert_eq!(remembered_after(&remote, None, Some("prod-2")).as_deref(), Some("prod-2"));
    assert_eq!(remembered_after(&remote, Some("This Mac"), Some("prod-2")).as_deref(), Some("prod-2"));
    assert_eq!(remembered_after(&remote, Some("prod-2"), Some("prod-2")).as_deref(), Some("prod-2"));
    assert_eq!(remembered_after(&remote, Some("prod-1"), None), None);
}
