//! The "Advanced…" part of a Logcat (openspec `logcat-advanced`, tasks 6.1
//! and 6.2), one component for the three places that choose a Logcat: Edit…
//! of a Logcat in Sources (`logcat_edit`), the Open picker's Android row
//! (`android`) and Device Settings › Logcat (`devices/settings`).
//!
//! Folded by default. Unfolded it holds the four fields (Filter on device,
//! Time, Line layout, Extra arguments), the read-only "Runs: …" line, and
//! what is wrong under the field that is wrong: an option a followed read
//! cannot take (`check_advanced`), a pid that is no number, a word the
//! connected device's Android does not know (greyed, with its reason).
//! Everything greyed here or elsewhere comes from [`LogcatShape`], never from
//! the layout's name, and is greyed with a tooltip, never hidden.

use crate::device::{Follow, LogcatSpec};
use crate::kit::*;
use crate::state::*;
use log_core::adb::advanced::{LogcatAdvanced, LogcatLayout, LogcatShape, LogcatTime, unsupported_message, unsupported_words};
use log_core::remote::PresetFields;
use log_core::remote::command::check_advanced;
use nsh_core::element::input;
use nsh_core::prelude::*;
use std::rc::Rc;

/// The width of the Process id field: a pid has at most ten digits.
const PID_W: f32 = 96.0; // token-ok: ten digits and the padding of a field
/// The width of the label of a row of this part ("Extra arguments").
const LABEL_W: f32 = 118.0; // token-ok: the longest label of the part at font::MONO

// ----- the state -------------------------------------------------------------

/// What is typed and chosen in the part: one signal per field, so that a
/// field keeps its text while the part around it is drawn again. `pid` is the
/// text of the Process id field (it may not be a number yet).
#[derive(Clone, Copy)]
pub struct AdvState {
    /// The part is unfolded.
    pub open: Signal<bool>,
    pub filter: Signal<String>,
    pub pid: Signal<String>,
    pub regex: Signal<String>,
    pub time: Signal<LogcatTime>,
    pub layout: Signal<LogcatLayout>,
    pub extra: Signal<String>,
}

impl AdvState {
    pub fn new() -> Self {
        AdvState { open: signal(false), filter: signal(String::new()), pid: signal(String::new()), regex: signal(String::new()), time: signal(LogcatTime::default()), layout: signal(LogcatLayout::default()), extra: signal(String::new()) }
    }

    /// The fields show `a` (the fold is left as it is).
    pub fn load(self, a: &LogcatAdvanced) {
        self.filter.set(a.device_filter.clone());
        self.pid.set(a.pid.map(|p| p.to_string()).unwrap_or_default());
        self.regex.set(a.regex.clone());
        self.time.set(a.time);
        self.layout.set(a.layout);
        self.extra.set(a.extra.clone());
    }

    /// What the fields say, as Advanced options. Tracked.
    pub fn get(self) -> LogcatAdvanced {
        build(&self.filter.get(), &self.pid.get(), &self.regex.get(), self.time.get(), self.layout.get(), &self.extra.get())
    }

    /// What the fields say, as Advanced options. Not tracked.
    pub fn get_untracked(self) -> LogcatAdvanced {
        build(&self.filter.get_untracked(), &self.pid.get_untracked(), &self.regex.get_untracked(), self.time.get_untracked(), self.layout.get_untracked(), &self.extra.get_untracked())
    }

    /// Why Save or Open is off, or `None` (see [`blocked_by`]). Tracked.
    pub fn blocked(self, apps: &[String]) -> Option<String> {
        blocked_by(&self.get(), &self.pid.get(), apps)
    }

    /// [`AdvState::blocked`], not tracked.
    pub fn blocked_untracked(self, apps: &[String]) -> Option<String> {
        blocked_by(&self.get_untracked(), &self.pid.get_untracked(), apps)
    }
}

impl Default for AdvState {
    fn default() -> Self {
        Self::new()
    }
}

// ----- what the fields mean ----------------------------------------------------

/// The text of the Process id field as a pid: none when empty, an error
/// naming what is wrong when it is not a number.
pub fn parse_pid(text: &str) -> Result<Option<u32>, String> {
    let t = text.trim();
    if t.is_empty() {
        return Ok(None);
    }
    t.parse::<u32>().map(Some).map_err(|_| format!("a process id is a number such as 1234, not “{t}”"))
}

/// The fields' texts as Advanced options: the texts trimmed, a blank regex
/// as none, a pid that is no number as none ([`parse_pid`] says why).
pub fn build(filter: &str, pid: &str, regex: &str, time: LogcatTime, layout: LogcatLayout, extra: &str) -> LogcatAdvanced {
    LogcatAdvanced {
        device_filter: filter.trim().to_string(),
        pid: parse_pid(pid).ok().flatten(),
        regex: if regex.trim().is_empty() { String::new() } else { regex.to_string() },
        time,
        layout,
        extra: extra.trim().to_string(),
    }
}

/// The read-only line under the part: the command the Logcat runs the first
/// time, with `buffers` (as `LogcatSpec::buffers_arg` writes them) and the
/// `lines` of the Live Window it asks for.
pub fn runs_line(buffers: &str, lines: u32, advanced: &LogcatAdvanced) -> String {
    let fields = PresetFields::Logcat { buffers: buffers.to_string(), lines, advanced: advanced.clone() };
    format!("Runs: {}", fields.first_command().unwrap_or_default())
}

/// The options a followed read refuses, as the lines under their fields:
/// those found in Filter on device, then those found in Extra arguments.
pub fn refused_lines(advanced: &LogcatAdvanced) -> (Vec<String>, Vec<String>) {
    let (mut filter, mut extra) = (Vec::new(), Vec::new());
    for r in check_advanced(advanced) {
        if r.in_filter {
            filter.push(r.to_string());
        } else {
            extra.push(r.to_string());
        }
    }
    (filter, extra)
}

/// The tooltip of the greyed App field: apps are set and the lines carry no
/// pid to tell them apart by (`LogcatShape`).
pub fn apps_need_pid(advanced: &LogcatAdvanced, apps: &[String]) -> Option<String> {
    if apps.iter().all(|a| a.trim().is_empty()) { None } else { LogcatShape::why_no_pid(advanced) }
}

/// Why Save, Open or Follow is off for these options: an option refused, a pid
/// that is no number, or apps set with a layout that has no pid. `None`: it
/// can go.
pub fn blocked_by(advanced: &LogcatAdvanced, pid_text: &str, apps: &[String]) -> Option<String> {
    if let Some(r) = check_advanced(advanced).first() {
        return Some(r.to_string());
    }
    if let Err(e) = parse_pid(pid_text) {
        return Some(e);
    }
    apps_need_pid(advanced, apps)
}

/// The tooltip of "Hide tag" and "Show tag" on a row of the Logcat `what`:
/// `None` when it has a tag column or is not a Logcat.
pub fn tag_grey_of(what: &Follow) -> Option<String> {
    match what {
        Follow::Logcat(spec) => LogcatShape::why_no_tag(&spec.advanced),
        _ => None,
    }
}

/// [`tag_grey_of`] for a row of the Log Space shown that came from `source`
/// (`ParsedRow::source`, the name of the file in its Sources): what the Line
/// Menu's "Hide tag" and "Show tag" ask before they are drawn. Not tracked.
pub fn tag_grey(w: Ws, source: &str) -> Option<String> {
    let id = w.file.with_untracked(|f| f.as_ref().map(|f| f.id))?;
    w.live.info.with_untracked(|m| m.get(&id).and_then(|i| i.files.iter().find(|f| f.name == source)).and_then(|f| tag_grey_of(&f.what)))
}

/// The Logcat that the file `source` of the Live Log Space shown follows
/// (its Advanced options say what its lines carry). Not tracked.
pub fn logcat_of(w: Ws, source: &str) -> Option<LogcatSpec> {
    let id = w.file.with_untracked(|f| f.as_ref().map(|f| f.id))?;
    w.live.info.with_untracked(|m| {
        m.get(&id).and_then(|i| i.files.iter().find(|f| f.name == source)).and_then(|f| match &f.what {
            Follow::Logcat(spec) => Some(spec.clone()),
            _ => None,
        })
    })
}

// ----- the device it reads --------------------------------------------------------

/// The Device a Logcat reads, as far as the part needs it: its name and its
/// Android release (empty when not known: nothing is then greyed for it).
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Reads {
    pub device: String,
    pub android: String,
}

impl Reads {
    /// `device`, with the Android release it told when it connected.
    pub fn of(w: Ws, device: &str) -> Reads {
        let info = w.dev.get(device).and_then(|d| crate::device::remote().adb_info(&d)).unwrap_or_default();
        Reads { device: device.to_string(), android: info.android }
    }
}

/// Why the options `probe` cannot be used on the Device, from its Android
/// release (`unsupported_message`), or `None`.
fn unsupported(reads: &Reads, probe: LogcatAdvanced) -> Option<String> {
    if reads.android.trim().is_empty() {
        return None;
    }
    let word = unsupported_words(&reads.android, &probe).into_iter().next()?;
    Some(unsupported_message(&reads.device, &reads.android, word))
}

// ----- the pieces --------------------------------------------------------------------

/// `v` greyed, with `why` as its tooltip and label, and `{id}-greyed` as its
/// test id; as it is when `why` is none.
fn grey(v: View, why: Option<String>, id: &str) -> View {
    match why {
        None => v,
        Some(why) => v.opacity(alpha::DISABLED).label(why.clone()).tooltip(crate::start::tip(why)).test_id(&format!("{id}-greyed")),
    }
}

/// The App field of a Logcat, greyed with its reason (never hidden) while
/// the layout in `adv` has no pid on its lines (`LogcatShape`): `make` builds
/// the field, as `devices::adb_tab::app_field` does.
pub fn app_greyed(adv: AdvState, id: &str, make: impl Fn() -> View + 'static) -> View {
    let why = computed(move || LogcatShape::why_no_pid(&adv.get()));
    let id = id.to_string();
    view().child(dynamic(move || {
        let why = why.get();
        let inner = untracked(|| make());
        grey(view().child(inner), why, &id)
    }))
}

/// A one-line text field bound to `value`.
fn text_field(value: Signal<String>, label: &'static str, hint: &'static str, id: &str, changed: Rc<dyn Fn()>) -> impl IntoElement {
    input()
        .flex_1()
        .h(px(size::SMALL_BAR_H))
        .px(px(sp::MD))
        .rounded(px(radius::MD))
        .border_1()
        .border_color(rgb(pal::LINE.get()))
        .bg(rgb(pal::BG.get()))
        .font_family(crate::kit::mono_family())
        .text_size(px(font::MD))
        .placeholder(hint)
        .label(label)
        .value(value)
        .on_change(move |s: &str| {
            value.set(s.to_string());
            changed();
        })
        .test_id(id)
}

/// A labeled row of the part.
fn arow(label: &'static str, control: impl IntoElement) -> View {
    view()
        .flex_row()
        .items_start()
        .min_h(px(size::SMALL_BAR_H))
        .child(ui(label).w(px(LABEL_W)).flex_none().h(px(size::SMALL_BAR_H)).text_size(px(font::MONO)).text_color(rgb(pal::MUTED.get())))
        .child(view().flex_1().min_w(px(0.0)).child(control))
}

/// The lines `items` in `color`, under their field (nothing when there are none).
fn messages(items: Vec<String>, color: u32, id: &str) -> View {
    if items.is_empty() {
        return view();
    }
    let mut col = view().gap(px(sp::XXS)).test_id(id);
    for m in items {
        col = col.child(text(m).font_family(SANS).text_size(px(font::MONO)).text_color(rgb(color)));
    }
    col
}

/// The part: the fold, and under it the fields. `id` is the test id of the
/// part (`{id}-toggle` folds it; `{id}-filter`, `-pid`, `-regex`,
/// `-time-ms|us|ns|boot`, `-layout-<word>`, `-extra` are its fields, `-runs`
/// the Runs line, `-filter-refused` and `-extra-refused` what is refused under
/// them, `-pid-error` a pid that is no number, `-unsupported` the words the
/// device lacks that are chosen; a greyed control has `{its id}-greyed`).
///
/// `runs` writes the Runs line for the options now typed (see [`runs_line`]),
/// `changed` is called after each change by the user (a field typed in, a
/// choice made, the fold).
pub fn part(adv: AdvState, id: &str, reads: Reads, runs: impl Fn(&LogcatAdvanced) -> String + 'static, changed: impl Fn() + 'static) -> View {
    let id: Rc<str> = Rc::from(id);
    let runs: Rc<dyn Fn(&LogcatAdvanced) -> String> = Rc::new(runs);
    let changed: Rc<dyn Fn()> = Rc::new(changed);
    let (ch, hid) = (changed.clone(), id.clone());
    let head = dynamic(move || {
        let open = adv.open.get();
        // Folded, what it holds is said beside the name.
        let folded = if open { String::new() } else { adv.get().summary().replace('\n', " · ") };
        let ch = ch.clone();
        row_btn()
            .gap(px(sp::XS))
            .px(px(sp::SM))
            .py(px(sp::XS))
            .label("Advanced…")
            .test_id(&format!("{hid}-toggle"))
            .on_press(move || {
                adv.open.update(|o| *o = !*o);
                ch();
            })
            .child(icon(if open { ic::CHEV_DOWN } else { ic::CHEV_RIGHT }, size::ICON_SM).text_color(rgb(pal::MUTED.get())))
            .child(ui("Advanced…").text_size(px(font::SM)).text_color(rgb(pal::MUTED.get())))
            .child(mono(folded).flex_1().min_w(px(0.0)).truncate().text_size(px(font::CAP)).text_color(rgb(pal::FAINT.get())))
    });
    let rid = id.clone();
    let rest = dynamic(move || {
        if !adv.open.get() {
            return view();
        }
        let (reads, runs, changed, id) = (reads.clone(), runs.clone(), changed.clone(), rid.clone());
        untracked(|| body(adv, id, reads, runs, changed))
    });
    view().gap(px(sp::XS)).test_id(&id).child(head).child(rest)
}

/// The unfolded fields. Made once per unfolding: a field keeps its text in
/// its signal, and what depends on what is typed is its own `dynamic`.
fn body(adv: AdvState, id: Rc<str>, reads: Reads, runs: Rc<dyn Fn(&LogcatAdvanced) -> String>, changed: Rc<dyn Fn()>) -> View {
    // Filter on device: specs, a pid, a regex.
    let pid_why = unsupported(&reads, LogcatAdvanced { pid: Some(1), ..Default::default() });
    let regex_why = unsupported(&reads, LogcatAdvanced { regex: "x".to_string(), ..Default::default() });
    let specs = view().flex_row().child(text_field(adv.filter, "Filter specs", "OkHttp:D *:S", &format!("{id}-filter"), changed.clone()));
    let pid = grey(view().flex_row().w(px(PID_W)).flex_none().child(text_field(adv.pid, "Process id", "pid", &format!("{id}-pid"), changed.clone())), pid_why, &format!("{id}-pid"));
    let regex = grey(view().flex_row().flex_1().min_w(px(0.0)).child(text_field(adv.regex, "Regex", "regex (-e)", &format!("{id}-regex"), changed.clone())), regex_why, &format!("{id}-regex"));
    let (rf, rp) = (id.clone(), id.clone());
    let refused_filter = dynamic(move || messages(refused_lines(&adv.get()).0, pal::ERROR.get(), &format!("{rf}-filter-refused")));
    let pid_error = dynamic(move || messages(parse_pid(&adv.pid.get()).err().into_iter().collect(), pal::ERROR.get(), &format!("{rp}-pid-error")));
    let device = view().gap(px(sp::XS)).child(specs).child(refused_filter).child(view().flex_row().gap(px(sp::SM)).child(pid).child(regex)).child(pid_error);

    // Time: ms, µs, ns, since boot. A word the Device's Android lacks is greyed.
    let times: [(LogcatTime, &'static str, &'static str); 4] = [(LogcatTime::Ms, "ms", "ms"), (LogcatTime::Us, "µs", "us"), (LogcatTime::Ns, "ns", "ns"), (LogcatTime::SinceBoot, "since boot", "boot")];
    let mut time_row = view().flex_row().flex_wrap().gap(px(sp::XS)).test_id(&format!("{id}-time"));
    for (t, label, key) in times {
        let why = unsupported(&reads, LogcatAdvanced { time: t, ..Default::default() });
        let cid = format!("{id}-time-{key}");
        let ch = changed.clone();
        let press: Box<dyn Fn()> = if why.is_some() {
            Box::new(|| {})
        } else {
            Box::new(move || {
                adv.time.set(t);
                ch();
            })
        };
        time_row = time_row.child(grey(view().child(soft_toggle(label, &cid, move || adv.time.get() == t, move || press())), why, &cid));
    }

    // Line layout: threadtime, time, brief, process, tag, thread, raw, long.
    let mut layout_row = view().flex_row().flex_wrap().gap(px(sp::XS)).test_id(&format!("{id}-layout"));
    for l in LogcatLayout::ALL {
        let cid = format!("{id}-layout-{}", l.word());
        let ch = changed.clone();
        layout_row = layout_row.child(view().child(soft_toggle(
            l.word(),
            &cid,
            move || adv.layout.get() == l,
            move || {
                adv.layout.set(l);
                ch();
            },
        )));
    }

    // Extra arguments.
    let re = id.clone();
    let refused_extra = dynamic(move || messages(refused_lines(&adv.get()).1, pal::ERROR.get(), &format!("{re}-extra-refused")));
    let extra = view().gap(px(sp::XS)).child(view().flex_row().child(text_field(adv.extra, "Extra arguments", "other logcat options", &format!("{id}-extra"), changed.clone()))).child(refused_extra);

    // What was chosen that the Device's Android lacks, and the command.
    let (r, ru, rr) = (reads.clone(), id.clone(), id.clone());
    let lacks = dynamic(move || {
        let a = adv.get();
        let mut said: Vec<String> = Vec::new();
        if a.time != LogcatTime::Ms {
            said.extend(unsupported(&r, LogcatAdvanced { time: a.time, ..Default::default() }));
        }
        if a.pid.is_some() {
            said.extend(unsupported(&r, LogcatAdvanced { pid: a.pid, ..Default::default() }));
        }
        if !a.regex.is_empty() {
            said.extend(unsupported(&r, LogcatAdvanced { regex: a.regex.clone(), ..Default::default() }));
        }
        messages(said, pal::WARN_TEXT.get(), &format!("{ru}-unsupported"))
    });
    let runs_row = dynamic(move || {
        let a = adv.get();
        view().child(text(runs(&a)).font_family(crate::kit::mono_family()).text_size(px(font::MONO)).text_color(rgb(pal::FG2.get())).test_id(&format!("{rr}-runs")))
    });

    view()
        .gap(px(sp::SM))
        .pb(px(sp::XS))
        .child(arow("Filter on device", device))
        .child(arow("Time", time_row))
        .child(arow("Line layout", layout_row))
        .child(arow("Extra arguments", extra))
        .child(lacks)
        .child(runs_row)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn adv(layout: LogcatLayout) -> LogcatAdvanced {
        LogcatAdvanced { layout, ..Default::default() }
    }

    #[test]
    fn the_fields_make_options_and_none_typed_is_all_defaults() {
        let a = build("  ", "", "  ", LogcatTime::Ms, LogcatLayout::Threadtime, "  ");
        assert!(a.is_default());
        let a = build(" OkHttp:D *:S ", " 1234 ", "boom", LogcatTime::Us, LogcatLayout::Time, " -s Foo ");
        assert_eq!(a.device_filter, "OkHttp:D *:S");
        assert_eq!(a.pid, Some(1234));
        assert_eq!(a.regex, "boom");
        assert_eq!((a.time, a.layout), (LogcatTime::Us, LogcatLayout::Time));
        assert_eq!(a.extra, "-s Foo");
    }

    #[test]
    fn a_pid_is_a_number_or_nothing() {
        assert_eq!(parse_pid(""), Ok(None));
        assert_eq!(parse_pid(" 42 "), Ok(Some(42)));
        assert!(parse_pid("abc").unwrap_err().contains("abc"));
        assert!(parse_pid("-3").is_err());
        // Not a number: no pid in the options, and the field says why.
        assert_eq!(build("", "abc", "", LogcatTime::Ms, LogcatLayout::Threadtime, "").pid, None);
        assert!(blocked_by(&LogcatAdvanced::default(), "abc", &[]).is_some());
        assert!(blocked_by(&LogcatAdvanced::default(), "42", &[]).is_none());
    }

    #[test]
    fn the_runs_line_is_the_command_of_the_first_run() {
        let plain = runs_line("main,system,crash", 500, &LogcatAdvanced::default());
        assert!(plain.starts_with("Runs: logcat -v threadtime -v year -v zone"), "{plain}");
        assert!(plain.ends_with("-b main,system,crash -T 500"), "{plain}");
        let a = LogcatAdvanced { layout: LogcatLayout::Time, time: LogcatTime::Us, device_filter: "OkHttp:D *:S".into(), ..Default::default() };
        let line = runs_line("main,system,crash", 500, &a);
        assert!(line.starts_with("Runs: logcat -v time -v year -v zone -v usec"), "{line}");
        assert!(line.contains("-b main,system,crash -T 500"), "{line}");
        // The command as the device gets it: `*` is quoted so that no shell globs it.
        assert!(line.ends_with("OkHttp:D '*:S'"), "{line}");
    }

    #[test]
    fn an_option_a_followed_read_cannot_take_is_said_under_its_field() {
        let a = LogcatAdvanced { extra: "-f /sdcard/log.txt".into(), ..Default::default() };
        let (filter, extra) = refused_lines(&a);
        assert!(filter.is_empty());
        assert_eq!(extra, vec!["-f writes to a file on the device: nothing would come here".to_string()]);
        assert_eq!(blocked_by(&a, "", &[]).as_deref(), Some("-f writes to a file on the device: nothing would come here"));
        assert!(refused_lines(&LogcatAdvanced::default()).0.is_empty());
    }

    #[test]
    fn apps_with_a_layout_that_has_no_pid_are_not_saved() {
        let apps = vec!["com.example.shop".to_string()];
        let why = "the app filter needs a pid on each line: layout tag has none";
        assert_eq!(apps_need_pid(&adv(LogcatLayout::Tag), &apps).as_deref(), Some(why));
        assert_eq!(blocked_by(&adv(LogcatLayout::Tag), "", &apps).as_deref(), Some(why));
        // No apps, or a layout with a pid: nothing greyed.
        assert_eq!(apps_need_pid(&adv(LogcatLayout::Tag), &[]), None);
        assert_eq!(apps_need_pid(&adv(LogcatLayout::Tag), &["  ".to_string()]), None);
        assert_eq!(apps_need_pid(&adv(LogcatLayout::Brief), &apps), None);
        assert_eq!(blocked_by(&adv(LogcatLayout::Threadtime), "", &apps), None);
        // Raw has no pid either.
        assert!(apps_need_pid(&adv(LogcatLayout::Raw), &apps).is_some());
    }

    #[test]
    fn hide_tag_is_greyed_on_the_rows_of_a_logcat_without_a_tag_column() {
        let logcat = |layout| Follow::Logcat(LogcatSpec { advanced: adv(layout), ..Default::default() });
        assert_eq!(tag_grey_of(&logcat(LogcatLayout::Process)).as_deref(), Some("this Logcat's lines have no tag column (layout process)"));
        assert!(tag_grey_of(&logcat(LogcatLayout::Thread)).is_some());
        assert!(tag_grey_of(&logcat(LogcatLayout::Raw)).is_some());
        assert_eq!(tag_grey_of(&logcat(LogcatLayout::Threadtime)), None);
        assert_eq!(tag_grey_of(&logcat(LogcatLayout::Tag)), None);
        // A row of anything else is not greyed by this.
        assert_eq!(tag_grey_of(&Follow::Command("dmesg".into())), None);
    }
}
