//! Highlight Templates and the Highlight state of one Log Space (openspec
//! change `per-space-highlight-templates`, ADR-0030): pure logic with no UI.
//!
//! A Log Space either follows a Highlight Template or has a list of its own
//! ([`SpaceHighlights`]); [`SpaceHighlights::effective`] gives the list the
//! view paints with. Rules kept here ([`HlRule`]) carry a Theme-independent
//! color ([`TemplateColor`]); the app-wide library of Templates is
//! `hl_template_store`.

use crate::filter_hl::{ColInfo, RULE_HUES, Rule, RuleKind, parse_rule};
use crate::hl_template_store::{HighlightTemplateStore, NameError};
use log_core::palette::{HighlightColor, Hue, Shade, Tone, format_hex};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap, HashSet};

/// A Highlight Rule's id: unique app-wide (`HighlightTemplateStore::next_rule_id`).
pub type RuleId = u64;
/// A Highlight Template's id: unique app-wide, never reused.
pub type TemplateId = u64;
/// A Template's revision: up by one at each "Lưu vào mẫu" (not by rename or ★).
pub type Rev = u64;

// ─── Format key ──────────────────────────────────────────────────────────────

/// What a Template hangs under: a Log Format (by its id) or Auto-detect.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub enum FormatKey {
    /// The Log Format with this id (`LogFormat::id`).
    Format(String),
    /// Lines read by Auto-detect (no Log Format).
    AutoDetect,
}

/// The text `FormatKey::AutoDetect` is stored as (a Log Format never has this id).
pub const AUTO_DETECT_KEY: &str = "auto-detect";

impl FormatKey {
    /// The key as stored in `highlight_templates.json`.
    pub fn as_str(&self) -> &str {
        match self {
            FormatKey::Format(id) => id,
            FormatKey::AutoDetect => AUTO_DETECT_KEY,
        }
    }

    /// The key read back from [`FormatKey::as_str`].
    pub fn from_key(s: &str) -> Self {
        if s == AUTO_DETECT_KEY { FormatKey::AutoDetect } else { FormatKey::Format(s.to_string()) }
    }

    /// The key of a Log Format id (None: Auto-detect).
    pub fn of_format(id: Option<&str>) -> Self {
        match id {
            Some(id) if !id.is_empty() => FormatKey::Format(id.to_string()),
            _ => FormatKey::AutoDetect,
        }
    }

    /// The Log Format id (None for Auto-detect).
    pub fn format_id(&self) -> Option<&str> {
        match self {
            FormatKey::Format(id) => Some(id),
            FormatKey::AutoDetect => None,
        }
    }
}

impl From<String> for FormatKey {
    fn from(s: String) -> Self {
        FormatKey::from_key(&s)
    }
}

impl From<FormatKey> for String {
    fn from(k: FormatKey) -> Self {
        match k {
            FormatKey::Format(id) => id,
            FormatKey::AutoDetect => AUTO_DETECT_KEY.to_string(),
        }
    }
}

// ─── Colors ──────────────────────────────────────────────────────────────────

/// A rule's color as a Template and a Log Space keep it: not an RGB of one
/// Theme, so it reads right in the light and the dark Theme. Written to JSON
/// as a number (the swatch), or text (`red-strong`, `#RRGGBB`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "ColorRepr", into = "ColorRepr")]
pub enum TemplateColor {
    /// The place of a hue in [`RULE_HUES`] (the six swatches of a new rule, medium shade).
    Swatch(usize),
    /// Any other cell of the Highlight Palette (as the clipboard writes `red-strong`).
    Palette { hue: Hue, shade: Shade },
    /// A free `0xRRGGBB`.
    Hex(u32),
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum ColorRepr {
    Index(usize),
    Text(String),
}

impl From<TemplateColor> for ColorRepr {
    fn from(c: TemplateColor) -> Self {
        match c {
            TemplateColor::Swatch(i) => ColorRepr::Index(i),
            other => ColorRepr::Text(other.name()),
        }
    }
}

impl TryFrom<ColorRepr> for TemplateColor {
    type Error = String;

    fn try_from(r: ColorRepr) -> Result<Self, String> {
        match r {
            ColorRepr::Index(i) if i < RULE_HUES.len() => Ok(TemplateColor::Swatch(i)),
            ColorRepr::Index(i) => Err(format!("no swatch {i}")),
            ColorRepr::Text(t) => parse_color(&t).ok_or_else(|| format!("not a color: {t}")),
        }
    }
}

const HUE_NAMES: [(Hue, &str); 10] = [
    (Hue::Red, "red"),
    (Hue::Orange, "orange"),
    (Hue::Amber, "amber"),
    (Hue::Lime, "lime"),
    (Hue::Green, "green"),
    (Hue::Teal, "teal"),
    (Hue::Cyan, "cyan"),
    (Hue::Blue, "blue"),
    (Hue::Purple, "purple"),
    (Hue::Pink, "pink"),
];

const SHADE_NAMES: [(Shade, &str); 3] = [(Shade::Light, "light"), (Shade::Medium, "medium"), (Shade::Strong, "strong")];

fn hue_name(h: Hue) -> &'static str {
    HUE_NAMES.iter().find(|(x, _)| *x == h).map_or("orange", |(_, n)| n)
}

fn shade_name(s: Shade) -> &'static str {
    SHADE_NAMES.iter().find(|(x, _)| *x == s).map_or("medium", |(_, n)| n)
}

fn parse_hex6(text: &str) -> Option<u32> {
    let t = text.trim().trim_start_matches('#');
    if t.len() != 6 || !t.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(t, 16).ok()
}

/// The color a clipboard line starts with: `hue`, `hue-shade` (names of the
/// Highlight Palette, any case) or `#RRGGBB`. A bare `hue` is its medium shade.
pub fn parse_color(token: &str) -> Option<TemplateColor> {
    let t = token.trim().to_ascii_lowercase();
    if let Some(hex) = t.strip_prefix('#') {
        return parse_hex6(hex).map(TemplateColor::Hex);
    }
    let (h, s) = match t.split_once('-') {
        Some((h, s)) => (h, Some(s)),
        None => (t.as_str(), None),
    };
    let hue = HUE_NAMES.iter().find(|(_, n)| *n == h)?.0;
    let shade = match s {
        None => Shade::Medium,
        Some(s) => SHADE_NAMES.iter().find(|(_, n)| *n == s)?.0,
    };
    Some(TemplateColor::palette(hue, shade))
}

impl TemplateColor {
    /// A palette cell; the medium shade of a hue of [`RULE_HUES`] is that swatch.
    pub fn palette(hue: Hue, shade: Shade) -> Self {
        match RULE_HUES.iter().position(|h| *h == hue) {
            Some(i) if shade == Shade::Medium => TemplateColor::Swatch(i),
            _ => TemplateColor::Palette { hue, shade },
        }
    }

    /// The color as `0xRRGGBB` for `tone` (pass `kit::pal::tone()` for the Theme in use).
    pub fn to_rgb(&self, tone: Tone) -> u32 {
        match *self {
            TemplateColor::Swatch(i) => HighlightColor::palette(RULE_HUES[i.min(RULE_HUES.len() - 1)], Shade::Medium).rgb(tone),
            TemplateColor::Palette { hue, shade } => HighlightColor::palette(hue, shade).rgb(tone),
            TemplateColor::Hex(rgb) => rgb & 0xFFFFFF,
        }
    }

    /// The color of a rule's `Rule::color` (an RGB of either Theme): a swatch
    /// of [`RULE_HUES`], another palette cell, else a free color. What the
    /// `spaces.json` migration uses (RGB to hue index).
    pub fn from_rgb(rgb: u32) -> Self {
        let rgb = rgb & 0xFFFFFF;
        for tone in [Tone::Light, Tone::Dark] {
            for (i, hue) in RULE_HUES.iter().enumerate() {
                if HighlightColor::palette(*hue, Shade::Medium).rgb(tone) == rgb {
                    return TemplateColor::Swatch(i);
                }
            }
        }
        for tone in [Tone::Light, Tone::Dark] {
            for (hue, _) in HUE_NAMES {
                for shade in Shade::ALL {
                    if HighlightColor::palette(hue, shade).rgb(tone) == rgb {
                        return TemplateColor::palette(hue, shade);
                    }
                }
            }
        }
        TemplateColor::Hex(rgb)
    }

    /// The color as the clipboard writes it: `orange`, `red-strong`, `#RRGGBB`.
    pub fn name(&self) -> String {
        match *self {
            TemplateColor::Swatch(i) => hue_name(RULE_HUES[i.min(RULE_HUES.len() - 1)]).to_string(),
            TemplateColor::Palette { hue, shade: Shade::Medium } => hue_name(hue).to_string(),
            TemplateColor::Palette { hue, shade } => format!("{}-{}", hue_name(hue), shade_name(shade)),
            TemplateColor::Hex(rgb) => format_hex(rgb),
        }
    }
}

// ─── Rules ───────────────────────────────────────────────────────────────────

/// A Highlight Rule as a Template and a Log Space keep it: no on/off (that is
/// the Log Space's, [`SpaceHighlights::off`]) and a Theme-independent color.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HlRule {
    /// Unique app-wide; copying a list keeps the ids, so `off` and "Xem khác biệt" match by id.
    pub id: RuleId,
    pub kind: RuleKind,
    /// The condition as the list writes it (`LEVEL = E`, `timeout && payment`).
    pub text: String,
    pub color: TemplateColor,
}

impl HlRule {
    /// `rule`'s condition in `color`; the color inside a column rule's kind is
    /// made canonical (it is set again from `color` by [`HlRule::to_rule`]).
    pub fn new(rule: &Rule, color: TemplateColor) -> Self {
        let mut kind = rule.kind.clone();
        if let RuleKind::Column(h) = &mut kind {
            h.color = HighlightColor::Custom("#000000".to_string());
        }
        HlRule { id: rule.id, kind, text: rule.text.clone(), color }
    }

    /// The rule as the Filter/Highlights panel keeps it (its `color` as an RGB of the Theme in use), minus the on/off.
    pub fn from_rule(rule: &Rule) -> Self {
        Self::new(rule, TemplateColor::from_rgb(rule.color))
    }

    /// The rule for the view: color for `tone`, `on` and `pinned` as the Log Space says.
    pub fn to_rule(&self, tone: Tone, on: bool, pinned: bool) -> Rule {
        let rgb = self.color.to_rgb(tone);
        let mut kind = self.kind.clone();
        if let RuleKind::Column(h) = &mut kind {
            h.color = HighlightColor::Custom(format_hex(rgb));
        }
        Rule { id: self.id, kind, text: self.text.clone(), color: rgb, on, pinned }
    }

    /// Same condition and color (the id does not count): what "giống hệt Template" compares.
    pub fn same_content(&self, other: &HlRule) -> bool {
        self.text == other.text && self.color == other.color && std::mem::discriminant(&self.kind) == std::mem::discriminant(&other.kind)
    }
}

/// `a` and `b` hold the same rules in the same order ([`HlRule::same_content`]).
pub fn same_list(a: &[HlRule], b: &[HlRule]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.same_content(y))
}

/// A Highlight Template: a named list of rules under one format.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Template {
    pub id: TemplateId,
    pub name: String,
    pub rev: Rev,
    pub rules: Vec<HlRule>,
}

// ─── The Highlight state of a Log Space ─────────────────────────────────────

/// Where a Log Space's rules come from.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// The Template's rules as they are now.
    Following { template: TemplateId },
    /// A list of its own; `from` is the Template and revision it was copied
    /// from (the ● of the title), None when it comes from no Template.
    Own { rules: Vec<HlRule>, from: Option<(TemplateId, Rev)> },
}

impl Default for Source {
    fn default() -> Self {
        Source::Own { rules: Vec::new(), from: None }
    }
}

/// The Highlight state of a Log Space or an Agent Tab (`SpaceEntry.highlights`).
/// The default is an empty list of its own.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SpaceHighlights {
    pub source: Source,
    /// Rules switched off: the Log Space's, kept by rule id (a BTreeSet so the file is stable).
    pub off: BTreeSet<RuleId>,
    /// Rules pinned to the overview ruler (at most `ruler::MAX_PINNED`): the Log Space's, by rule id. A pinned rule that is switched off stays pinned.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub pinned: BTreeSet<RuleId>,
    /// "Bỏ qua": the Template and revision whose "changed" line was dismissed.
    pub dismissed: Option<(TemplateId, Rev)>,
}

/// Pinning a rule to the overview ruler when `ruler::MAX_PINNED` are pinned already.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PinFull;

impl PinFull {
    pub fn message(self) -> String {
        format!("Only {} rules can be pinned to the ruler. Unpin one first.", crate::ruler::MAX_PINNED)
    }
}

/// The "Template đã đổi" line of a Log Space.
#[derive(Clone, Debug, PartialEq)]
pub struct TemplateChanged {
    pub template: TemplateId,
    pub name: String,
    pub rev: Rev,
}

/// What the Highlights title says.
#[derive(Clone, Debug, PartialEq)]
pub struct Header {
    /// The Template's name (a deleted one: the name it had); None when there is none to name.
    pub name: Option<String>,
    /// The ● : own list copied from a Template that still exists.
    pub edited: bool,
    /// The Template followed or copied from was deleted ("‹tên› đã bị xoá").
    pub gone: bool,
}

/// The result of comparing a Log Space's own list with a Template's.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Diff {
    /// Rules only the Template has (the "Thêm" button).
    pub only_template: Vec<HlRule>,
    /// Rules both have, with another color or condition: (the Log Space's, the Template's) (the "Lấy" button).
    pub changed: Vec<(HlRule, HlRule)>,
    /// Rules only the Log Space has.
    pub only_own: Vec<HlRule>,
}

impl Diff {
    /// Nothing differs.
    pub fn is_empty(&self) -> bool {
        self.only_template.is_empty() && self.changed.is_empty() && self.only_own.is_empty()
    }
}

/// How `own` differs from `template`, rules matched by [`HlRule::id`].
pub fn diff(own: &[HlRule], template: &[HlRule]) -> Diff {
    let mut d = Diff::default();
    for t in template {
        match own.iter().find(|o| o.id == t.id) {
            None => d.only_template.push(t.clone()),
            Some(o) if !o.same_content(t) => d.changed.push((o.clone(), t.clone())),
            Some(_) => {}
        }
    }
    for o in own {
        if !template.iter().any(|t| t.id == o.id) {
            d.only_own.push(o.clone());
        }
    }
    d
}

impl SpaceHighlights {
    /// Follows Template `template`.
    pub fn following(template: TemplateId) -> Self {
        SpaceHighlights { source: Source::Following { template }, ..Default::default() }
    }

    /// A list of its own that comes from no Template.
    pub fn own(rules: Vec<HlRule>) -> Self {
        SpaceHighlights { source: Source::Own { rules, from: None }, ..Default::default() }
    }

    /// What a Log Space opened for the first time has: follows the ★ of `key`, or an empty own list.
    pub fn starting(store: &HighlightTemplateStore, key: &FormatKey) -> Self {
        match store.default_id(key) {
            Some(id) => Self::following(id),
            None => Self::default(),
        }
    }

    /// An own list from the rules of the old Project list (migration of `spaces.json` v1): order and color kept, `on = false` rules go to `off`.
    pub fn from_legacy(rules: &[Rule]) -> Self {
        let mut h = Self::own(rules.iter().map(HlRule::from_rule).collect());
        h.off = rules.iter().filter(|r| !r.on).map(|r| r.id).collect();
        h
    }

    /// Whether the Log Space follows a Template (no ●, no own list).
    pub fn is_following(&self) -> bool {
        matches!(self.source, Source::Following { .. })
    }

    /// The Template followed (None when the Log Space has its own list).
    pub fn following_id(&self) -> Option<TemplateId> {
        match self.source {
            Source::Following { template } => Some(template),
            Source::Own { .. } => None,
        }
    }

    /// The Template this list was copied from, if it was (Own with `from`).
    pub fn from(&self) -> Option<(TemplateId, Rev)> {
        match &self.source {
            Source::Own { from, .. } => *from,
            Source::Following { .. } => None,
        }
    }

    /// The Template followed or copied from, whichever applies.
    pub fn linked_template(&self) -> Option<TemplateId> {
        self.following_id().or(self.from().map(|f| f.0))
    }

    /// The rules in force, in order, as Template rules (no on/off): the Template's when following (none if it is gone), else the own list.
    pub fn rules(&self, store: &HighlightTemplateStore) -> Vec<HlRule> {
        match &self.source {
            Source::Following { template } => store.get(*template).map(|t| t.rules.clone()).unwrap_or_default(),
            Source::Own { rules, .. } => rules.clone(),
        }
    }

    /// The effective list for the view (`w.fh.rules`): [`SpaceHighlights::rules`] with colors for `tone` and `on = !off.contains(id)`.
    pub fn effective(&self, store: &HighlightTemplateStore, tone: Tone) -> Vec<Rule> {
        self.rules(store).iter().map(|r| r.to_rule(tone, !self.off.contains(&r.id), self.pinned.contains(&r.id))).collect()
    }

    /// [`SpaceHighlights::effective`] for the Theme in use.
    pub fn effective_now(&self, store: &HighlightTemplateStore) -> Vec<Rule> {
        self.effective(store, crate::kit::pal::tone())
    }

    /// Whether rule `id` is switched on in this Log Space.
    pub fn is_on(&self, id: RuleId) -> bool {
        !self.off.contains(&id)
    }

    /// Switches rule `id` on or off. Never leaves the Template (no ●). Whether anything changed.
    pub fn set_on(&mut self, id: RuleId, on: bool) -> bool {
        if on { self.off.remove(&id) } else { self.off.insert(id) }
    }

    /// Whether rule `id` is pinned to the overview ruler.
    pub fn is_pinned(&self, id: RuleId) -> bool {
        self.pinned.contains(&id)
    }

    /// Pins rule `id` to the overview ruler, or lets it go. Pinning a fourth rule
    /// changes nothing and says so (`Err`); the `Ok` is whether anything changed.
    pub fn set_pinned(&mut self, id: RuleId, pin: bool) -> Result<bool, PinFull> {
        if !pin {
            return Ok(self.pinned.remove(&id));
        }
        if self.pinned.contains(&id) {
            return Ok(false);
        }
        if self.pinned.len() >= crate::ruler::MAX_PINNED {
            return Err(PinFull);
        }
        Ok(self.pinned.insert(id))
    }

    /// Flips rule `id`'s switch; the new state (true: on).
    pub fn flip(&mut self, id: RuleId) -> bool {
        let on = !self.is_on(id);
        self.set_on(id, on);
        on
    }

    /// Changes the rules in force with `f` (the way the panel changes a `Vec<Rule>`):
    /// while following, the Template's list is copied into the Log Space first
    /// (ids kept, `from` set), and when the result is the Template's list again
    /// the Log Space follows it again. `f` sees `on` as the Log Space has it
    /// and what it does to `on` is ignored (use [`SpaceHighlights::set_on`]).
    /// Whether the list changed; unchanged leaves the state as it was.
    pub fn edit(&mut self, store: &HighlightTemplateStore, tone: Tone, f: impl FnOnce(&mut Vec<Rule>)) -> bool {
        let old = self.rules(store);
        let mut rules: Vec<Rule> = old.iter().map(|r| r.to_rule(tone, self.is_on(r.id), self.is_pinned(r.id))).collect();
        f(&mut rules);
        let next: Vec<HlRule> = rules
            .iter()
            .map(|r| match old.iter().find(|o| o.id == r.id) {
                Some(o) if o.to_rule(tone, r.on, r.pinned) == *r => o.clone(),
                _ => HlRule::from_rule(r),
            })
            .collect();
        self.edit_hl(store, |v| *v = next)
    }

    /// [`SpaceHighlights::edit`] on [`HlRule`]s, with no Theme in it.
    pub fn edit_hl(&mut self, store: &HighlightTemplateStore, f: impl FnOnce(&mut Vec<HlRule>)) -> bool {
        let cur = self.rules(store);
        let mut next = cur.clone();
        f(&mut next);
        if next == cur {
            return false;
        }
        let from = match &self.source {
            Source::Following { template } => Some((*template, store.get(*template).map_or(0, |t| t.rev))),
            Source::Own { from, .. } => *from,
        };
        self.source = Source::Own { rules: next, from };
        self.follow_if_identical(store);
        true
    }

    /// An own list that has come back to the Template's (same rules, colors and order; on/off aside) follows it again, and `off` goes with the rules. Whether it does now.
    pub fn follow_if_identical(&mut self, store: &HighlightTemplateStore) -> bool {
        let back = match &self.source {
            Source::Own { rules, from: Some((id, _)) } => store.get(*id).filter(|t| same_list(rules, &t.rules)).map(|t| {
                let map: HashMap<RuleId, RuleId> = rules.iter().zip(&t.rules).map(|(o, t)| (o.id, t.id)).collect();
                let ids = |set: &BTreeSet<RuleId>| set.iter().filter_map(|i| map.get(i).copied()).collect::<BTreeSet<RuleId>>();
                (*id, ids(&self.off), ids(&self.pinned))
            }),
            _ => None,
        };
        match back {
            Some((id, off, pinned)) => {
                self.source = Source::Following { template: id };
                self.off = off;
                self.pinned = pinned;
                self.dismissed = None;
                true
            }
            None => {
                self.prune_off(store);
                false
            }
        }
    }

    fn prune_off(&mut self, store: &HighlightTemplateStore) {
        if self.off.is_empty() && self.pinned.is_empty() {
            return;
        }
        let ids: HashSet<RuleId> = self.rules(store).iter().map(|r| r.id).collect();
        self.off.retain(|i| ids.contains(i));
        self.pinned.retain(|i| ids.contains(i));
    }

    /// "Về lại mẫu" / "Lấy bản mẫu": drops the own list and follows the Template it came from. False when there is none (or it is gone).
    pub fn revert(&mut self, store: &HighlightTemplateStore) -> bool {
        let Some((id, _)) = self.from() else { return false };
        let Some(t) = store.get(id) else { return false };
        let ids: HashSet<RuleId> = t.rules.iter().map(|r| r.id).collect();
        self.off.retain(|i| ids.contains(i));
        self.pinned.retain(|i| ids.contains(i));
        self.source = Source::Following { template: id };
        self.dismissed = None;
        true
    }

    /// The picker's choice of a Template: follow it, dropping any own list. False when `id` does not exist.
    pub fn choose_template(&mut self, store: &HighlightTemplateStore, id: TemplateId) -> bool {
        if store.get(id).is_none() {
            return false;
        }
        self.source = Source::Following { template: id };
        self.dismissed = None;
        self.prune_off(store);
        true
    }

    /// The picker's "Chỉ Log Space này": an empty list of its own, from no Template.
    pub fn choose_none(&mut self) {
        self.source = Source::default();
        self.off.clear();
        self.pinned.clear();
        self.dismissed = None;
    }

    /// The Log Space's format key changed to `key`: following goes to the ★ of `key` (none: an empty own list); an own list stays and forgets its Template (no more "changed" lines).
    pub fn switch_format(&mut self, store: &HighlightTemplateStore, key: &FormatKey) {
        if self.is_following() {
            *self = Self::starting(store, key);
            return;
        }
        if let Source::Own { from, .. } = &mut self.source {
            *from = None;
        }
        self.dismissed = None;
    }

    /// The Template deleted (`deleted`, as it was): a Log Space following it keeps its rules as an own list that remembers the Template (`from`), so the title can say it is gone. Whether this Log Space changed.
    pub fn on_template_deleted(&mut self, deleted: &Template) -> bool {
        match &self.source {
            Source::Following { template } if *template == deleted.id => {
                self.source = Source::Own { rules: deleted.rules.clone(), from: Some((deleted.id, deleted.rev)) };
                self.dismissed = None;
                true
            }
            _ => false,
        }
    }

    /// Repairs a state that points at a Template that does not exist (a damaged or old file): following becomes an empty own list that remembers the Template. Whether it changed.
    pub fn normalize(&mut self, store: &HighlightTemplateStore) -> bool {
        match &self.source {
            Source::Following { template } if store.get(*template).is_none() => {
                self.source = Source::Own { rules: Vec::new(), from: Some((*template, 0)) };
                self.off.clear();
                self.pinned.clear();
                true
            }
            _ => false,
        }
    }

    /// What the Highlights title says: the Template's name, ●, or that it is gone.
    pub fn header(&self, store: &HighlightTemplateStore) -> Header {
        match &self.source {
            Source::Following { template } => match store.get(*template) {
                Some(t) => Header { name: Some(t.name.clone()), edited: false, gone: false },
                None => Header { name: store.deleted_name(*template).map(str::to_string), edited: false, gone: true },
            },
            Source::Own { from: Some((id, _)), .. } => match store.get(*id) {
                Some(t) => Header { name: Some(t.name.clone()), edited: true, gone: false },
                None => Header { name: store.deleted_name(*id).map(str::to_string), edited: false, gone: true },
            },
            Source::Own { from: None, .. } => Header { name: None, edited: false, gone: false },
        }
    }

    /// The "Template đã đổi" line: this Log Space has its own list from a Template that still exists, whose `rev` is newer than the copy's and is not the one dismissed.
    pub fn changed_notice(&self, store: &HighlightTemplateStore) -> Option<TemplateChanged> {
        let (id, rev) = self.from()?;
        let t = store.get(id)?;
        if t.rev <= rev || self.dismissed == Some((id, t.rev)) {
            return None;
        }
        Some(TemplateChanged { template: id, name: t.name.clone(), rev: t.rev })
    }

    /// "Bỏ qua": hides the "changed" line until the Template changes again. Whether there was a line to hide.
    pub fn dismiss(&mut self, store: &HighlightTemplateStore) -> bool {
        match self.changed_notice(store) {
            Some(n) => {
                self.dismissed = Some((n.template, n.rev));
                true
            }
            None => false,
        }
    }

    /// "Xem khác biệt": how the own list differs from the Template it came from (None: no such Template).
    pub fn diff_from_template(&self, store: &HighlightTemplateStore) -> Option<Diff> {
        let Source::Own { rules, from: Some((id, _)) } = &self.source else { return None };
        Some(diff(rules, &store.get(*id)?.rules))
    }

    /// "Thêm"/"Lấy": the Template's rule `rule` goes into the own list, replacing the one with its id, else at the end. False when there is no such Template rule.
    pub fn take_rule(&mut self, store: &HighlightTemplateStore, rule: RuleId) -> bool {
        let Some((id, _)) = self.from() else { return false };
        let Some(t) = store.get(id).and_then(|t| t.rules.iter().find(|r| r.id == rule).cloned()) else { return false };
        self.edit_hl(store, |v| match v.iter().position(|r| r.id == t.id) {
            Some(i) => v[i] = t,
            None => v.push(t),
        });
        true
    }

    /// Paste: `pasted` (from [`from_clipboard_text`]) joins the list ([`merge_pasted`]) or, with `replace`, becomes it. Whether the list changed.
    pub fn paste(&mut self, store: &HighlightTemplateStore, pasted: Vec<HlRule>, replace: bool) -> bool {
        self.edit_hl(store, |v| {
            if replace {
                v.clear();
            }
            merge_pasted(v, pasted);
        })
    }

    /// "Lưu vào mẫu": writes the own list into the Template it came from (`rev` up by one, on/off not written) and follows it again. The new `rev`; None when the Log Space has no such Template.
    pub fn save_into_template(&mut self, store: &mut HighlightTemplateStore) -> Option<Rev> {
        let (id, rules) = match &self.source {
            Source::Own { rules, from: Some((id, _)) } => (*id, rules.clone()),
            _ => return None,
        };
        let rev = store.save_into(id, rules)?;
        self.source = Source::Following { template: id };
        self.dismissed = None;
        Some(rev)
    }

    /// "Lưu thành mẫu mới": a new Template named `name` under `key` with the rules in force (on/off not written), followed from now on. Fails when the name is empty or taken in that format.
    pub fn save_as_new(&mut self, store: &mut HighlightTemplateStore, key: &FormatKey, name: &str) -> Result<TemplateId, NameError> {
        let rules = self.rules(store);
        let id = store.create(key, name, rules)?;
        self.source = Source::Following { template: id };
        self.dismissed = None;
        Ok(id)
    }
}

// ─── Clipboard ───────────────────────────────────────────────────────────────

/// What a paste read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pasted {
    /// The rules read, in order (new ids from the `next_id` given).
    pub rules: Vec<HlRule>,
    /// How many non-blank lines could not be read (the section says "N dòng bị bỏ").
    pub skipped: usize,
}

/// The text Copy writes: one rule a line, `<color> <condition>` (color as [`TemplateColor::name`]); on/off is not written.
pub fn to_clipboard_text(rules: &[HlRule]) -> String {
    rules.iter().map(|r| format!("{} {}", r.color.name(), r.text.replace(['\r', '\n'], " "))).collect::<Vec<_>>().join("\n")
}

/// Reads pasted text, one rule a line: the first word is the color, the rest the
/// condition as New rule reads it against `columns` (so a Search Expression may
/// hold spaces). Blank lines are ignored; unreadable ones are counted in `skipped`.
/// `next_id` gives each rule's id; `tone` is only for reading (the colors stay Theme-free).
pub fn from_clipboard_text(text: &str, columns: &[ColInfo], tone: Tone, next_id: &mut dyn FnMut() -> RuleId) -> Pasted {
    let mut out = Pasted::default();
    let mut spare: Option<RuleId> = None;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let (word, rest) = match line.split_once(char::is_whitespace) {
            Some((a, b)) => (a, b.trim()),
            None => (line, ""),
        };
        let Some(color) = parse_color(word) else {
            out.skipped += 1;
            continue;
        };
        let id = spare.take().unwrap_or_else(|| next_id());
        match parse_rule(id, rest, color.to_rgb(tone), columns) {
            Ok(rule) => out.rules.push(HlRule::new(&rule, color)),
            Err(_) => {
                spare = Some(id);
                out.skipped += 1;
            }
        }
    }
    out
}

/// Adds `pasted` to the end of `list`; a rule whose condition is already there (case aside) recolors that rule instead of being added again.
pub fn merge_pasted(list: &mut Vec<HlRule>, pasted: Vec<HlRule>) {
    for p in pasted {
        match list.iter_mut().find(|r| r.text.eq_ignore_ascii_case(&p.text)) {
            Some(r) => r.color = p.color,
            None => list.push(p),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::filter_hl::rule_colors_for;

    fn hr(id: RuleId, text: &str, color: TemplateColor) -> HlRule {
        HlRule { id, kind: RuleKind::Expr(text.to_string()), text: text.to_string(), color }
    }

    fn logcat() -> FormatKey {
        FormatKey::Format("builtin-logcat".to_string())
    }

    /// A store with one Template "Crash" under logcat: FATAL (swatch 0), ANR (swatch 1).
    fn store() -> (HighlightTemplateStore, TemplateId) {
        let mut s = HighlightTemplateStore::default();
        let a = s.next_rule_id();
        let b = s.next_rule_id();
        let id = s.create(&logcat(), "Crash", vec![hr(a, "FATAL", TemplateColor::Swatch(0)), hr(b, "ANR", TemplateColor::Swatch(1))]).unwrap();
        (s, id)
    }

    #[test]
    fn color_swatches_round_trip_through_rgb_of_both_tones() {
        for tone in [Tone::Light, Tone::Dark] {
            for (i, rgb) in rule_colors_for(tone).into_iter().enumerate() {
                assert_eq!(TemplateColor::Swatch(i).to_rgb(tone), rgb);
                assert_eq!(TemplateColor::from_rgb(rgb), TemplateColor::Swatch(i));
            }
        }
        assert_eq!(TemplateColor::from_rgb(0x123456), TemplateColor::Hex(0x123456));
        let strong = TemplateColor::palette(Hue::Red, Shade::Strong);
        assert_eq!(TemplateColor::from_rgb(strong.to_rgb(Tone::Light)), strong);
    }

    #[test]
    fn color_names_parse_and_write_and_json_is_a_number_or_text() {
        assert_eq!(parse_color("orange"), Some(TemplateColor::Swatch(0)));
        assert_eq!(parse_color("Orange-Medium"), Some(TemplateColor::Swatch(0)));
        assert_eq!(parse_color("red-strong"), Some(TemplateColor::Palette { hue: Hue::Red, shade: Shade::Strong }));
        assert_eq!(parse_color("red"), Some(TemplateColor::Palette { hue: Hue::Red, shade: Shade::Medium }));
        assert_eq!(parse_color("#ff8000"), Some(TemplateColor::Hex(0xFF8000)));
        assert_eq!(parse_color("orange-huge"), None);
        assert_eq!(parse_color("#12345"), None);
        assert_eq!(parse_color("LEVEL"), None);
        for c in [TemplateColor::Swatch(3), TemplateColor::Palette { hue: Hue::Teal, shade: Shade::Light }, TemplateColor::Hex(0x0A0B0C)] {
            assert_eq!(parse_color(&c.name()), Some(c));
            let json = serde_json::to_string(&c).unwrap();
            assert_eq!(serde_json::from_str::<TemplateColor>(&json).unwrap(), c);
        }
        assert_eq!(serde_json::to_string(&TemplateColor::Swatch(2)).unwrap(), "2");
        assert!(serde_json::from_str::<TemplateColor>("9").is_err());
    }

    #[test]
    fn a_rule_goes_to_the_view_in_the_color_of_the_tone_and_back() {
        let r = hr(7, "FATAL", TemplateColor::Swatch(2));
        let light = r.to_rule(Tone::Light, true, false);
        assert_eq!(light.color, rule_colors_for(Tone::Light)[2]);
        assert_eq!(HlRule::from_rule(&light), r);
        assert_eq!(HlRule::from_rule(&r.to_rule(Tone::Dark, false, false)), r);
    }

    #[test]
    fn following_shows_the_templates_rules_and_a_missing_template_is_empty() {
        let (s, id) = store();
        let h = SpaceHighlights::following(id);
        let eff = h.effective(&s, Tone::Light);
        assert_eq!(eff.iter().map(|r| r.text.as_str()).collect::<Vec<_>>(), ["FATAL", "ANR"]);
        assert!(eff.iter().all(|r| r.on));
        assert_eq!(eff[1].color, rule_colors_for(Tone::Light)[1]);
        assert!(SpaceHighlights::following(999).effective(&s, Tone::Light).is_empty());
        assert!(SpaceHighlights::default().effective(&s, Tone::Light).is_empty());
    }

    #[test]
    fn a_new_space_follows_the_star_of_its_format() {
        let (mut s, id) = store();
        assert_eq!(SpaceHighlights::starting(&s, &logcat()), SpaceHighlights::following(id));
        assert_eq!(SpaceHighlights::starting(&s, &FormatKey::AutoDetect), SpaceHighlights::default());
        s.clear_default(&logcat());
        assert_eq!(SpaceHighlights::starting(&s, &logcat()), SpaceHighlights::default());
    }

    #[test]
    fn switching_a_rule_off_does_not_leave_the_template_and_survives_a_new_rule() {
        let (mut s, id) = store();
        let mut h = SpaceHighlights::following(id);
        let w = s.get(id).unwrap().rules[1].id;
        assert!(h.set_on(w, false));
        assert!(h.is_following());
        assert!(!h.effective(&s, Tone::Light)[1].on);
        // The Template gains a rule: the Log Space has it, and the rule stays off.
        let n = s.next_rule_id();
        let mut rules = s.get(id).unwrap().rules.clone();
        rules.push(hr(n, "OOM", TemplateColor::Swatch(2)));
        s.save_into(id, rules).unwrap();
        let eff = h.effective(&s, Tone::Light);
        assert_eq!(eff.len(), 3);
        assert_eq!(eff.iter().map(|r| r.on).collect::<Vec<_>>(), [true, false, true]);
        assert!(h.flip(w));
        assert!(h.is_on(w));
    }

    #[test]
    fn an_edit_copies_the_template_and_an_identical_list_follows_it_again() {
        let (mut s, id) = store();
        let mut h = SpaceHighlights::following(id);
        let off_id = s.get(id).unwrap().rules[0].id;
        h.set_on(off_id, false);
        let n = s.next_rule_id();
        // Add a rule: no longer following, copied from rev 1, ids kept.
        assert!(h.edit_hl(&s, |v| v.push(hr(n, "pid = 4412", TemplateColor::Swatch(3)))));
        assert_eq!(h.from(), Some((id, 1)));
        assert!(!h.is_following());
        assert_eq!(h.header(&s), Header { name: Some("Crash".into()), edited: true, gone: false });
        assert_eq!(h.rules(&s).len(), 3);
        assert_eq!(h.rules(&s)[0].id, off_id);
        assert_eq!(s.get(id).unwrap().rules.len(), 2);
        // The switch is the Log Space's: still off.
        assert!(!h.is_on(off_id));
        // Take the added rule away again: identical, so it follows again, off kept.
        assert!(h.edit_hl(&s, |v| v.retain(|r| r.id != n)));
        assert!(h.is_following());
        assert_eq!(h.header(&s), Header { name: Some("Crash".into()), edited: false, gone: false });
        assert!(!h.is_on(off_id));
    }

    #[test]
    fn an_edit_that_changes_nothing_leaves_the_state_alone() {
        let (s, id) = store();
        let mut h = SpaceHighlights::following(id);
        assert!(!h.edit_hl(&s, |_| {}));
        assert!(!h.edit(&s, Tone::Light, |_| {}));
        assert!(h.is_following());
    }

    #[test]
    fn identical_ignores_ids_and_carries_off_over_to_the_templates_ids() {
        let (s, id) = store();
        let mut h = SpaceHighlights::following(id);
        // Recolor, then delete and re-add the very same rule under a new id, and switch it off.
        assert!(h.edit_hl(&s, |v| v[0].color = TemplateColor::Swatch(4)));
        assert!(!h.is_following());
        assert!(h.edit_hl(&s, |v| {
            v[0] = hr(500, "FATAL", TemplateColor::Swatch(0));
        }));
        // Identical in content: follows again (id 500 was not the Template's).
        assert!(h.is_following());
        // The same with a switch on the re-added rule.
        let mut h = SpaceHighlights::following(id);
        h.edit_hl(&s, |v| v[0].color = TemplateColor::Swatch(4));
        h.set_on(h.rules(&s)[0].id, false);
        let first = h.rules(&s)[0].id;
        h.edit_hl(&s, |v| v[0].color = TemplateColor::Swatch(0));
        assert!(h.is_following());
        assert!(!h.is_on(first), "same id: still off");
    }

    #[test]
    fn edit_with_rules_keeps_what_it_did_not_touch_and_maps_the_colors() {
        let (s, id) = store();
        let mut h = SpaceHighlights::following(id);
        let target = s.get(id).unwrap().rules[1].id;
        let purple = rule_colors_for(Tone::Light)[4];
        assert!(h.edit(&s, Tone::Light, |v| {
            let r = v.iter_mut().find(|r| r.id == target).unwrap();
            r.color = purple;
        }));
        let rules = h.rules(&s);
        assert_eq!(rules[0], s.get(id).unwrap().rules[0]);
        assert_eq!(rules[1].color, TemplateColor::Swatch(4));
        assert_eq!(h.from(), Some((id, 1)));
        // Back to the original color: follows again.
        let orig = rule_colors_for(Tone::Light)[1];
        assert!(h.edit(&s, Tone::Light, |v| v.iter_mut().find(|r| r.id == target).unwrap().color = orig));
        assert!(h.is_following());
    }

    #[test]
    fn revert_and_choosing_drop_the_own_list() {
        let (mut s, id) = store();
        let other = s.create(&logcat(), "Network", vec![hr(900, "timeout", TemplateColor::Swatch(5))]).unwrap();
        let mut h = SpaceHighlights::following(id);
        h.edit_hl(&s, |v| v.truncate(1));
        assert!(!h.is_following());
        assert!(h.revert(&s));
        assert_eq!(h.following_id(), Some(id));
        assert_eq!(h.rules(&s).len(), 2);
        assert!(!h.revert(&s));
        h.edit_hl(&s, |v| v.truncate(1));
        assert!(h.choose_template(&s, other));
        assert_eq!(h.following_id(), Some(other));
        assert!(!h.choose_template(&s, 12345));
        h.choose_none();
        assert_eq!(h, SpaceHighlights::default());
    }

    #[test]
    fn a_changed_template_is_told_once_and_dismiss_holds_until_the_next_change() {
        let (mut s, id) = store();
        let mut h = SpaceHighlights::following(id);
        assert_eq!(h.changed_notice(&s), None);
        h.edit_hl(&s, |v| v.truncate(1));
        assert_eq!(h.changed_notice(&s), None, "nothing changed yet");
        let n = s.next_rule_id();
        let mut rules = s.get(id).unwrap().rules.clone();
        rules.push(hr(n, "DEBUG_CRASH", TemplateColor::Swatch(2)));
        s.save_into(id, rules.clone()).unwrap();
        let note = h.changed_notice(&s).unwrap();
        assert_eq!((note.template, note.rev, note.name.as_str()), (id, 2, "Crash"));
        assert!(h.dismiss(&s));
        assert_eq!(h.changed_notice(&s), None);
        assert!(!h.dismiss(&s));
        // Survives a round trip through the file.
        let again: SpaceHighlights = serde_json::from_str(&serde_json::to_string(&h).unwrap()).unwrap();
        assert_eq!(again, h);
        assert_eq!(again.changed_notice(&s), None);
        // Changed again: told again.
        rules.push(hr(s.next_rule_id(), "more", TemplateColor::Swatch(3)));
        s.save_into(id, rules).unwrap();
        assert_eq!(h.changed_notice(&s).unwrap().rev, 3);
        // A followed Template never gives a line.
        assert_eq!(SpaceHighlights::following(id).changed_notice(&s), None);
    }

    #[test]
    fn a_deleted_template_is_gone_for_followers_and_for_copies() {
        let (mut s, id) = store();
        let mut follower = SpaceHighlights::following(id);
        let mut copy = SpaceHighlights::following(id);
        copy.edit_hl(&s, |v| v.truncate(1));
        let before = follower.clone();
        let d = s.delete(id).unwrap();
        assert!(follower.on_template_deleted(&d.template));
        assert!(!copy.on_template_deleted(&d.template));
        assert_eq!(follower.rules(&s).len(), 2, "keeps the rules");
        assert_eq!(follower.header(&s), Header { name: Some("Crash".into()), edited: false, gone: true });
        assert_eq!(copy.header(&s).gone, true);
        assert_eq!(copy.rules(&s).len(), 1);
        assert_eq!(copy.changed_notice(&s), None);
        // A Log Space that still follows it (not told): empty, then repaired to an own empty list.
        let mut stale = before.clone();
        assert!(stale.effective(&s, Tone::Light).is_empty());
        assert!(stale.normalize(&s));
        assert_eq!(stale.header(&s).gone, true);
        // Undo of the deletion brings the Template back and the caller puts the saved state back.
        s.restore(d);
        assert_eq!(before.rules(&s).len(), 2);
        assert_eq!(before.header(&s).gone, false);
    }

    #[test]
    fn diff_lists_what_only_the_template_has_what_differs_and_what_only_the_space_has() {
        let a = hr(1, "A", TemplateColor::Swatch(0));
        let b = hr(2, "B", TemplateColor::Swatch(1));
        let c = hr(3, "C", TemplateColor::Swatch(2));
        let own = vec![a.clone(), hr(2, "B", TemplateColor::Swatch(4)), hr(9, "mine", TemplateColor::Swatch(0))];
        let template = vec![a.clone(), b.clone(), c.clone()];
        let d = diff(&own, &template);
        assert_eq!(d.only_template, vec![c]);
        assert_eq!(d.changed, vec![(own[1].clone(), b)]);
        assert_eq!(d.only_own, vec![own[2].clone()]);
        assert!(diff(&template, &template).is_empty());
        // The text differing counts as changed too.
        let d = diff(&[hr(1, "A2", TemplateColor::Swatch(0))], &[a]);
        assert_eq!(d.changed.len(), 1);
    }

    #[test]
    fn taking_a_rule_from_the_diff_adds_or_replaces_and_can_end_following_again() {
        let (mut s, id) = store();
        let mut h = SpaceHighlights::following(id);
        h.edit_hl(&s, |v| {
            v.truncate(1);
            v[0].color = TemplateColor::Swatch(5);
        });
        let n = s.next_rule_id();
        let mut rules = s.get(id).unwrap().rules.clone();
        rules.push(hr(n, "DEBUG_CRASH", TemplateColor::Swatch(3)));
        s.save_into(id, rules).unwrap();
        let d = h.diff_from_template(&s).unwrap();
        assert_eq!((d.only_template.len(), d.changed.len(), d.only_own.len()), (2, 1, 0));
        let fatal = d.changed[0].1.id;
        assert!(h.take_rule(&s, fatal));
        assert!(h.take_rule(&s, s.get(id).unwrap().rules[1].id));
        assert!(!h.is_following());
        assert!(h.take_rule(&s, n));
        assert_eq!(h.rules(&s).last().unwrap().text, "DEBUG_CRASH");
        assert!(h.is_following(), "all taken, in the Template's order: identical");
        assert!(!h.take_rule(&s, 31337));
    }

    #[test]
    fn save_into_the_template_writes_the_list_without_off_and_follows_it() {
        let (mut s, id) = store();
        let mut h = SpaceHighlights::following(id);
        let n = s.next_rule_id();
        h.edit_hl(&s, |v| v.push(hr(n, "pid = 4412", TemplateColor::Swatch(3))));
        h.set_on(n, false);
        assert_eq!(h.save_into_template(&mut s), Some(2));
        assert_eq!(h.following_id(), Some(id));
        assert_eq!(s.get(id).unwrap().rules.len(), 3);
        assert_eq!(s.get(id).unwrap().rev, 2);
        // The switch is still the Log Space's.
        assert!(!h.is_on(n));
        let other = SpaceHighlights::following(id);
        assert_eq!(other.effective(&s, Tone::Light).len(), 3);
        assert!(other.effective(&s, Tone::Light).iter().all(|r| r.on));
        // Nothing to save into when it comes from no Template.
        assert_eq!(SpaceHighlights::default().save_into_template(&mut s), None);
    }

    #[test]
    fn save_as_new_keeps_the_switches_and_refuses_a_taken_name() {
        let (mut s, id) = store();
        let mut h = SpaceHighlights::following(id);
        let w = s.get(id).unwrap().rules[1].id;
        h.edit_hl(&s, |v| v[0].color = TemplateColor::Swatch(5));
        h.set_on(w, false);
        assert_eq!(h.save_as_new(&mut s, &logcat(), "crash"), Err(NameError::Duplicate));
        assert_eq!(h.save_as_new(&mut s, &logcat(), "  "), Err(NameError::Empty));
        let q = h.save_as_new(&mut s, &logcat(), "Quiet").unwrap();
        assert_eq!(h.following_id(), Some(q));
        assert!(s.get(q).unwrap().rules.iter().any(|r| r.id == w));
        assert!(!h.is_on(w), "still off in this Log Space");
        assert_eq!(s.get(id).unwrap().rules[0].color, TemplateColor::Swatch(0), "the old one is untouched");
    }

    #[test]
    fn up_to_three_rules_are_pinned_to_the_ruler_and_a_switched_off_one_stays_pinned() {
        let (s, id) = store();
        let ids: Vec<RuleId> = s.get(id).unwrap().rules.iter().map(|r| r.id).collect();
        let mut h = SpaceHighlights::following(id);
        // Two rules of the Template and a third: the ids need only be told apart.
        let pins = [ids[0], ids[1], 9_001];
        for r in pins {
            assert_eq!(h.set_pinned(r, true), Ok(true));
        }
        assert_eq!(h.set_pinned(ids[0], true), Ok(false), "pinned already: nothing to say");
        assert_eq!(h.set_pinned(9_999, true), Err(PinFull), "a fourth is refused");
        assert!(!h.is_pinned(9_999));
        h.set_on(ids[1], false);
        assert!(h.is_pinned(ids[1]), "off, still pinned");
        assert_eq!(h.set_pinned(ids[0], false), Ok(true));
        assert_eq!(h.set_pinned(9_999, true), Ok(true), "room again");
        assert_eq!(h.set_pinned(ids[0], false), Ok(false));
    }

    #[test]
    fn pins_are_kept_with_the_log_space_and_old_state_has_none() {
        let (s, id) = store();
        let ids: Vec<RuleId> = s.get(id).unwrap().rules.iter().map(|r| r.id).collect();
        let mut h = SpaceHighlights::following(id);
        h.set_pinned(ids[1], true).unwrap();
        let back: SpaceHighlights = serde_json::from_str(&serde_json::to_string(&h).unwrap()).unwrap();
        assert_eq!(back.pinned.iter().copied().collect::<Vec<_>>(), [ids[1]]);
        let old: SpaceHighlights = serde_json::from_str("{}").unwrap();
        assert!(old.pinned.is_empty());
        // Following the Template again after an edit and back keeps the pin on the same rule.
        h.edit_hl(&s, |v| v[0].color = TemplateColor::Swatch(5));
        h.edit_hl(&s, |v| v[0].color = TemplateColor::Swatch(0));
        assert_eq!(h.pinned.len(), 1);
        h.choose_none();
        assert!(h.pinned.is_empty(), "a list of its own from no Template has no pin to keep");
    }

    #[test]
    fn a_format_change_moves_followers_to_the_new_star_and_keeps_own_lists() {
        let (mut s, id) = store();
        let plain = FormatKey::Format("plain".into());
        let errors = s.create(&plain, "Errors", vec![hr(800, "error", TemplateColor::Swatch(0))]).unwrap();
        let mut follower = SpaceHighlights::following(id);
        follower.switch_format(&s, &plain);
        assert_eq!(follower.following_id(), Some(errors));
        let mut none = SpaceHighlights::following(id);
        none.switch_format(&s, &FormatKey::Format("nginx".into()));
        assert_eq!(none, SpaceHighlights::default());
        let mut own = SpaceHighlights::following(id);
        own.edit_hl(&s, |v| v.truncate(1));
        own.switch_format(&s, &plain);
        assert_eq!(own.from(), None);
        assert_eq!(own.rules(&s).len(), 1);
        assert_eq!(own.header(&s), Header { name: None, edited: false, gone: false });
    }

    #[test]
    fn migration_of_the_old_list_keeps_order_color_and_switches() {
        let tone = Tone::Light;
        let c = rule_colors_for(tone);
        let old = vec![
            Rule { id: 1, kind: RuleKind::Expr("a".into()), text: "a".into(), color: c[3], on: true, pinned: false },
            Rule { id: 2, kind: RuleKind::Expr("b".into()), text: "b".into(), color: 0x123456, on: false, pinned: false },
        ];
        let h = SpaceHighlights::from_legacy(&old);
        assert_eq!(h.from(), None);
        assert_eq!(h.rules(&HighlightTemplateStore::default()).iter().map(|r| r.color).collect::<Vec<_>>(), [TemplateColor::Swatch(3), TemplateColor::Hex(0x123456)]);
        assert_eq!(h.off.iter().copied().collect::<Vec<_>>(), [2]);
        let eff = h.effective(&HighlightTemplateStore::default(), tone);
        assert_eq!(eff[0], old[0]);
        assert_eq!((eff[1].on, eff[1].color), (false, 0x123456));
    }

    #[test]
    fn spaces_highlights_json_round_trips_and_reads_from_nothing() {
        let (s, id) = store();
        let mut h = SpaceHighlights::following(id);
        h.edit_hl(&s, |v| v[0].color = TemplateColor::Hex(0xABCDEF));
        h.set_on(h.rules(&s)[1].id, false);
        let json = serde_json::to_string(&h).unwrap();
        assert_eq!(serde_json::from_str::<SpaceHighlights>(&json).unwrap(), h);
        assert_eq!(serde_json::from_str::<SpaceHighlights>("{}").unwrap(), SpaceHighlights::default());
    }

    fn level_col() -> ColInfo {
        ColInfo { key: "level".into(), name: "LEVEL".into(), values: Vec::new(), overflow: false, lines: 0 }
    }

    fn ids() -> impl FnMut() -> RuleId {
        let mut n = 100;
        move || {
            n += 1;
            n
        }
    }

    #[test]
    fn clipboard_writes_a_line_per_rule_and_reads_it_back() {
        let cols = [level_col()];
        let text = "orange LEVEL = E\nred-strong timeout && payment\n#336699 FATAL";
        let p = from_clipboard_text(text, &cols, Tone::Light, &mut ids());
        assert_eq!(p.skipped, 0);
        assert_eq!(p.rules.len(), 3);
        assert_eq!(p.rules[0].color, TemplateColor::Swatch(0));
        assert!(matches!(p.rules[0].kind, RuleKind::Column(_)));
        assert_eq!(p.rules[0].text, "LEVEL = E");
        // A Search Expression with spaces is one condition, not a color and words.
        assert_eq!(p.rules[1].text, "timeout && payment");
        assert_eq!(p.rules[1].color, TemplateColor::Palette { hue: Hue::Red, shade: Shade::Strong });
        assert_eq!(p.rules[2].color, TemplateColor::Hex(0x336699));
        assert_eq!(p.rules.iter().map(|r| r.id).collect::<Vec<_>>(), [101, 102, 103]);
        // What Copy writes reads back the same.
        let out = to_clipboard_text(&p.rules);
        assert_eq!(out.lines().count(), 3);
        let again = from_clipboard_text(&out, &cols, Tone::Dark, &mut ids());
        assert_eq!(again.skipped, 0);
        assert!(same_list(&again.rules, &p.rules));
    }

    #[test]
    fn clipboard_drops_bad_lines_and_counts_them_but_not_blank_ones() {
        let cols = [level_col()];
        let p = from_clipboard_text("orange foo\n\nnot-a-color bar\nblue\n   \npink baz", &cols, Tone::Light, &mut ids());
        assert_eq!(p.rules.iter().map(|r| r.text.as_str()).collect::<Vec<_>>(), ["foo", "baz"]);
        assert_eq!(p.skipped, 2);
        // The ids of dropped lines are not wasted.
        assert_eq!(p.rules.iter().map(|r| r.id).collect::<Vec<_>>(), [101, 102]);
        assert_eq!(from_clipboard_text("", &cols, Tone::Light, &mut ids()), Pasted::default());
    }

    #[test]
    fn paste_appends_recolors_a_repeated_condition_and_replace_swaps_the_list() {
        let (s, id) = store();
        let cols: [ColInfo; 0] = [];
        let mut h = SpaceHighlights::following(id);
        let p = from_clipboard_text("blue FATAL\ngreen brand new", &cols, Tone::Light, &mut ids());
        assert!(h.paste(&s, p.rules, false));
        let rules = h.rules(&s);
        assert_eq!(rules.len(), 3, "FATAL is not added twice");
        assert_eq!((rules[0].text.as_str(), rules[0].color), ("FATAL", TemplateColor::Swatch(3)));
        assert_eq!(rules[2].text, "brand new");
        assert!(!h.is_following());
        let p = from_clipboard_text("pink only this", &cols, Tone::Light, &mut ids());
        assert!(h.paste(&s, p.rules, true));
        assert_eq!(h.rules(&s).len(), 1);
        // Pasting what the Template has returns to it.
        let mut h = SpaceHighlights::following(id);
        let text = to_clipboard_text(&s.get(id).unwrap().rules);
        let p = from_clipboard_text(&text, &cols, Tone::Light, &mut ids());
        assert!(!h.paste(&s, p.rules.clone(), false), "same conditions and colors: nothing changes");
        h.paste(&s, p.rules, true);
        assert!(h.is_following(), "the same list again follows the Template");
    }
}
