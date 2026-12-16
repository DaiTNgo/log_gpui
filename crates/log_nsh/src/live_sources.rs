//! The rules of a Live Log Space that follows several Devices
//! (`multi-device-live-space`), apart from any window, so they can be tested
//! without one: the name a file joining from another Device is suggested, the
//! Live text of the status bar, the Sources button's count, how a Clock Offset
//! reads and moves a TIMESTAMP, and which Device the Terminal runs on.
//! The Live Log Space's UI (`live::sources`, `live::ui`, `terminal`) calls them.

/// A Clock Offset moves by this many milliseconds at a press of − or +.
pub const STEP_MS: i64 = 100;
/// The most a Clock Offset is, either way: one hour.
pub const MAX_MS: i64 = 3_600_000;

// ----- names ---------------------------------------------------------------------

/// The name a file called `base` on `device` gets in a Log Space whose files
/// are `taken`, each a name and the Device it is on (Devices as shown: "This
/// Mac" for the files of this computer). `base` when no file has it; when a
/// file of the same Device has it, the number (`app 2.log`); when only files
/// of other Devices have it, the Device (`app.log@prod-2`), because it says
/// more than a number.
pub fn suggest_name(base: &str, device: &str, taken: &[(String, String)]) -> String {
    let names: Vec<String> = taken.iter().map(|(n, _)| n.clone()).collect();
    if !names.iter().any(|n| n == base) {
        return base.to_string();
    }
    if taken.iter().any(|(n, d)| n == base && d == device) {
        return crate::space::numbered(base, &names);
    }
    let with = format!("{base}@{device}");
    if !names.iter().any(|n| *n == with) {
        return with;
    }
    // Two files of that name on that Device: the number after the Device.
    (2..).map(|n| format!("{base}@{device} {n}")).find(|n| !names.iter().any(|t| t == n)).unwrap_or(with)
}

// ----- the status bar and the Sources button -------------------------------------

/// The Devices a Live Log Space follows files on, once each in the order
/// they come ("this computer" among them for its local files).
pub fn distinct(devices: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for d in devices {
        if !out.contains(d) {
            out.push(d.clone());
        }
    }
    out
}

/// The Devices of the status bar's Live text: their names up to two
/// ("prod-1, prod-2"), else how many ("3 Devices"). `devices` are as shown.
pub fn devices_text(devices: &[String]) -> String {
    let d = distinct(devices);
    match d.len() {
        0 => String::new(),
        1 | 2 => d.join(", "),
        n => format!("{n} Devices"),
    }
}

/// The status bar's Live text: "Live · prod-1, prod-2", "Live · 3 Devices";
/// with some files not live, "Live · prod-2 · 3/4".
pub fn live_text(devices: &[String], live: usize, total: usize) -> String {
    let on = devices_text(devices);
    if live < total { format!("Live · {on} · {live}/{total}") } else { format!("Live · {on}") }
}

/// What the Sources button adds to its name while some source is unticked: "2 of 3".
pub fn sources_count_text(shown: usize, total: usize) -> Option<String> {
    (shown < total).then(|| format!("{shown} of {total}"))
}

// ----- the Clock Offset ----------------------------------------------------------

/// `ms` moved one step (`up`: later, else earlier), kept within ±1 hour.
pub fn step_offset(ms: i64, up: bool) -> i64 {
    let next = if up { ms + STEP_MS } else { ms - STEP_MS };
    next.clamp(-MAX_MS, MAX_MS)
}

/// How a Clock Offset reads: `+1.20s`, `-0.30s`; `0.00s` for none.
pub fn offset_text(ms: i64) -> String {
    let sign = match ms {
        0 => "",
        m if m > 0 => "+",
        _ => "-",
    };
    format!("{sign}{}.{:02}s", ms.abs() / 1000, (ms.abs() % 1000) / 10)
}

/// What the TIMESTAMP cell adds beside the adjusted time: the offset when
/// it is not 0 (`+1.20s`), nothing otherwise.
pub fn offset_suffix(ms: i64) -> Option<String> {
    (ms != 0).then(|| offset_text(ms))
}

/// The characters the TIMESTAMP cell adds at most (` +3600.00s`), for its column's width.
pub const SUFFIX_CHARS: usize = 11;

/// A TIMESTAMP as its cell shows it with Clock Offset `ms`: the time in the
/// file plus the offset, and the offset beside it (`10:42:07.180 +1.20s`).
/// `None` when the offset is 0: the cell shows the file's text as it is.
pub fn shown_time(text: &str, ms: i64) -> Option<String> {
    let suffix = offset_suffix(ms)?;
    Some(match shift_time(text, ms) {
        Some(t) => format!("{t} {suffix}"),
        None => format!("{text} {suffix}"),
    })
}

/// `text` with the clock in it (`10:42:05.980`, with its date before it when
/// it has one) moved by `ms` milliseconds. A fraction keeps its digits; a
/// time without one gets milliseconds when the offset has any. `None` when
/// `text` holds no `HH:MM:SS`.
pub fn shift_time(text: &str, ms: i64) -> Option<String> {
    let b = text.as_bytes();
    let at = (0..b.len().saturating_sub(7)).find(|&i| clock_at(b, i))?;
    let (h, m, s) = (num(b, at), num(b, at + 3), num(b, at + 6));
    let mut end = at + 8;
    // The fraction: `.980`, `,980`, up to nine digits.
    let sep = b.get(end).copied().filter(|c| *c == b'.' || *c == b',');
    let mut frac_digits = 0usize;
    let mut frac_ns: i64 = 0;
    if sep.is_some() {
        let digits = b[end + 1..].iter().take_while(|c| c.is_ascii_digit()).take(9).count();
        if digits > 0 {
            frac_digits = digits;
            let n: i64 = text[end + 1..end + 1 + digits].parse().ok()?;
            frac_ns = n * 10i64.pow(9 - digits as u32);
            end += 1 + digits;
        }
    }
    const DAY_NS: i64 = 86_400_000_000_000;
    let day_ns = ((h * 60 + m) * 60 + s) * 1_000_000_000 + frac_ns + ms * 1_000_000;
    let carry = day_ns.div_euclid(DAY_NS);
    let rest = day_ns.rem_euclid(DAY_NS);
    let (hh, mm, ss) = (rest / 3_600_000_000_000, rest / 60_000_000_000 % 60, rest / 1_000_000_000 % 60);
    let frac = rest % 1_000_000_000;
    let mut clock = format!("{hh:02}:{mm:02}:{ss:02}");
    let digits = if frac_digits > 0 { frac_digits } else if ms % 1000 != 0 { 3 } else { 0 };
    if digits > 0 {
        let sep = sep.map_or('.', char::from);
        clock.push(sep);
        clock.push_str(&format!("{:09}", frac)[..digits]);
    }
    // A day crossed moves the date in front of the clock, when there is one.
    let mut head = text[..at].to_string();
    if carry != 0 {
        if let Some((start, date)) = date_before(text, at) {
            head = format!("{}{}{}", &text[..start], shifted_date(&date, carry), &text[start + 10..at]);
        }
    }
    Some(format!("{head}{clock}{}", &text[end..]))
}

/// Whether `HH:MM:SS` starts at `i` (not inside a longer run of digits).
fn clock_at(b: &[u8], i: usize) -> bool {
    let d = |k: usize| b.get(i + k).is_some_and(u8::is_ascii_digit);
    let ok = d(0) && d(1) && b[i + 2] == b':' && d(3) && d(4) && b[i + 5] == b':' && d(6) && d(7);
    ok && (i == 0 || !b[i - 1].is_ascii_digit()) && num(b, i) < 24 && num(b, i + 3) < 60 && num(b, i + 6) < 60
}

/// The two digits at `i`.
fn num(b: &[u8], i: usize) -> i64 {
    ((b[i] - b'0') as i64) * 10 + (b[i + 1] - b'0') as i64
}

/// The `YYYY-MM-DD` (or `YYYY/MM/DD`) that ends one separator before the
/// clock at `at`: where it starts and its text.
fn date_before(text: &str, at: usize) -> Option<(usize, String)> {
    let b = text.as_bytes();
    if at < 11 || !matches!(b[at - 1], b' ' | b'T') {
        return None;
    }
    let start = at - 11;
    if !text.is_char_boundary(start) || !text.is_char_boundary(start + 10) {
        return None;
    }
    let s = &text[start..start + 10];
    let sb = s.as_bytes();
    let digits = |r: std::ops::Range<usize>| sb[r].iter().all(u8::is_ascii_digit);
    let ok = digits(0..4) && digits(5..7) && digits(8..10) && sb[4] == sb[7] && matches!(sb[4], b'-' | b'/');
    ok.then(|| (start, s.to_string()))
}

/// `date` (`2026-12-08`) `days` later.
fn shifted_date(date: &str, days: i64) -> String {
    let sep = date.as_bytes()[4] as char;
    let (y, m, d) = (date[0..4].parse::<i64>().unwrap_or(1970), date[5..7].parse::<i64>().unwrap_or(1), date[8..10].parse::<i64>().unwrap_or(1));
    let (y, m, d) = civil_from_days(days_from_civil(y, m, d) + days);
    format!("{y:04}{sep}{m:02}{sep}{d:02}")
}

/// Days since 1970-01-01 of a civil date (proleptic Gregorian).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The civil date `z` days after 1970-01-01.
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

// ----- the Terminal's Device -----------------------------------------------------

/// Where a Terminal Command runs in a Live Log Space.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum TermPick {
    /// The Log Space follows nothing a Terminal can run on (only files of
    /// this computer, or Devices with no Shell): no Terminal.
    NoTerminal,
    /// On this Device.
    Run(String),
    /// Several Devices and no way to tell: ask which of these.
    Ask(Vec<String>),
}

/// Which Device a Terminal Command runs on. `remote`: the Devices of the
/// Log Space a Terminal can run on, in order (files of this computer are
/// never among them: the Terminal runs nothing on this computer);
/// `selected`: the Device of the selected row, if a row is selected (a file
/// of this computer, or a Device not in `remote`, picks nothing);
/// `remembered`: the Device the user chose when asked.
///
/// One Device: it, without asking. Several: the selected row's Device, else
/// the one chosen before, else ask.
pub fn terminal_pick(remote: &[String], selected: Option<&str>, remembered: Option<&str>) -> TermPick {
    match remote {
        [] => TermPick::NoTerminal,
        [one] => TermPick::Run(one.clone()),
        many => {
            if let Some(d) = selected.filter(|d| many.iter().any(|m| m == d)) {
                return TermPick::Run(d.to_string());
            }
            match remembered.filter(|d| many.iter().any(|m| m == d)) {
                Some(d) => TermPick::Run(d.to_string()),
                None => TermPick::Ask(many.to_vec()),
            }
        }
    }
}

/// The choice the Terminal remembers after a row is selected: it stays until
/// a row of another Device is selected, then it is forgotten (a row of that
/// Device decides while it is selected, and with none selected the Terminal asks again).
pub fn remembered_after(remote: &[String], selected: Option<&str>, remembered: Option<&str>) -> Option<String> {
    match selected.filter(|d| remote.iter().any(|m| m == d)) {
        Some(d) if remembered != Some(d) => None,
        _ => remembered.map(str::to_string),
    }
}
