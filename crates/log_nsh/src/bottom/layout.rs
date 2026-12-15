//! The Bottom View's layout: its parts, the place of each, their order and
//! sizes, and how `bottom_view.tsv` keeps them.

use std::path::PathBuf;

/// A part of the Bottom View, and which tab it shows: the Terminal and the
/// Inspector are tabs there too while the layout puts them in a tab.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FpTab {
    Focus,
    Bookmarks,
    Terminal,
    Inspector,
}

/// The groups, in the order of the tab row.
pub const KINDS: [FpTab; 4] = [FpTab::Focus, FpTab::Bookmarks, FpTab::Terminal, FpTab::Inspector];

pub(super) fn idx(k: FpTab) -> usize {
    match k {
        FpTab::Focus => 0,
        FpTab::Bookmarks => 1,
        FpTab::Terminal => 2,
        FpTab::Inspector => 3,
    }
}

/// The start of a part's test ids.
pub(super) fn id_of(k: FpTab) -> &'static str {
    match k {
        FpTab::Focus => "fp",
        FpTab::Bookmarks => "bm",
        FpTab::Terminal => "term",
        FpTab::Inspector => "insp",
    }
}

pub(super) fn key_of(k: FpTab) -> &'static str {
    match k {
        FpTab::Focus => "focus",
        FpTab::Bookmarks => "bookmarks",
        FpTab::Terminal => "terminal",
        FpTab::Inspector => "inspector",
    }
}

pub(super) fn name_of(k: FpTab) -> &'static str {
    match k {
        FpTab::Focus => "Focus Tab",
        FpTab::Bookmarks => "Bookmarks",
        FpTab::Terminal => "Terminal",
        FpTab::Inspector => "Inspector",
    }
}

/// Where a part sits.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    /// Its tab in the row (it shows while the tab is open).
    Tab,
    /// The left of the Bottom View.
    Left,
    /// The right of the Bottom View.
    Right,
    /// In a window of its own.
    Window,
}

impl Place {
    pub(super) fn key(self) -> &'static str {
        match self {
            Place::Tab => "tab",
            Place::Left => "left",
            Place::Right => "right",
            Place::Window => "window",
        }
    }

    /// What `key` wrote; an older file's `split` is Right and its `float` a tab.
    fn parse(s: &str) -> Option<Place> {
        match s {
            "split" => Some(Place::Right),
            "float" => Some(Place::Tab),
            _ => [Place::Tab, Place::Left, Place::Right, Place::Window].into_iter().find(|p| p.key() == s),
        }
    }

    /// Left or Right: a half of the Bottom View.
    pub fn is_side(self) -> bool {
        matches!(self, Place::Left | Place::Right)
    }
}

pub const MIN_BOTTOM_H: f32 = 120.0;
pub const MAX_BOTTOM_H: f32 = 800.0;
pub const MIN_SPLIT_W: f32 = 240.0;
pub const MAX_SPLIT_W: f32 = 1200.0;
/// The first width of a part on a side.
pub const SPLIT_W: f32 = 380.0;

/// The narrowest part `k` gets beside others: room for what it shows
/// (a Focus Tab's Find bar, a Bookmark card's head) without cutting it.
pub fn min_width(k: FpTab) -> f32 {
    match k {
        FpTab::Focus => 360.0,
        FpTab::Bookmarks => 260.0,
        FpTab::Terminal | FpTab::Inspector => 220.0,
    }
}
/// The left and right docks: their first widths and how far a splitter takes them.
pub const LEFT_DOCK_W: f32 = 250.0;
pub const RIGHT_DOCK_W: f32 = 320.0;
pub const MIN_LEFT_DOCK_W: f32 = 180.0;
pub const MAX_LEFT_DOCK_W: f32 = 520.0;
pub const MIN_RIGHT_DOCK_W: f32 = 240.0;
pub const MAX_RIGHT_DOCK_W: f32 = 640.0;

/// What `bottom_view.tsv` keeps for the whole app: the places, the open
/// group, and the sizes. Whether the Bottom View shows is not kept: it
/// lives with each Log Space for the session.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Layout {
    pub places: [Place; 4],
    pub open: FpTab,
    pub bottom_h: f32,
    /// The width of each part when on a side, Left or Right alike (by `idx`).
    pub widths: [f32; 4],
    /// The order of the parts on a side, left to right (a ⋮⋮ dropped beside another part changes it).
    pub order: [FpTab; 4],
    /// The widths of the left and right docks.
    pub left_w: f32,
    pub right_w: f32,
}

impl Default for Layout {
    fn default() -> Self {
        Layout { places: [Place::Tab; 4], open: FpTab::Focus, bottom_h: 300.0, widths: [SPLIT_W; 4], order: KINDS, left_w: LEFT_DOCK_W, right_w: RIGHT_DOCK_W }
    }
}

impl Layout {
    pub fn place(&self, k: FpTab) -> Place {
        self.places[idx(k)]
    }

    /// `k` moved to `place`; the others stay where they are.
    pub fn moved(mut self, k: FpTab, place: Place) -> Self {
        self.places[idx(k)] = place;
        self
    }

    /// The parts on `side` (Left or Right), left to right.
    pub fn on(&self, side: Place) -> Vec<FpTab> {
        self.order.into_iter().filter(|&k| self.place(k) == side).collect()
    }

    /// `k` moved next to `o` (on `o`'s side): just left of it, or right of it when `after`.
    pub fn beside(mut self, k: FpTab, o: FpTab, after: bool) -> Self {
        if k == o {
            return self;
        }
        self.places[idx(k)] = self.place(o);
        self.move_in_order(k, o, after)
    }

    /// Swaps `a` and `b` in `self.order` (no-op if `a == b`).
    pub fn swap_order(mut self, a: FpTab, b: FpTab) -> Self {
        if a == b {
            return self;
        }
        if let (Some(ia), Some(ib)) = (
            self.order.iter().position(|&x| x == a),
            self.order.iter().position(|&x| x == b),
        ) {
            self.order.swap(ia, ib);
        }
        self
    }

    /// Moves `k` in `self.order` to just before `o` (or after `o` when `after` is true),
    /// without changing `places`.
    pub fn move_in_order(mut self, k: FpTab, o: FpTab, after: bool) -> Self {
        if k == o {
            return self;
        }
        let mut v: Vec<FpTab> = self.order.into_iter().filter(|&x| x != k).collect();
        let at = v.iter().position(|&x| x == o).map_or(v.len(), |i| i + usize::from(after));
        v.insert(at, k);
        self.order.copy_from_slice(&v);
        self
    }

    /// Detaches `k` to `side` (`Place::Left` or `Place::Right`), and if `target` is
    /// `Some((o, after))`, moves `k` beside `o` in `self.order`.
    pub fn detach_to_side(mut self, k: FpTab, side: Place, target: Option<(FpTab, bool)>) -> Self {
        if !side.is_side() {
            return self;
        }
        self.places[idx(k)] = side;
        if let Some((o, after)) = target {
            self = self.move_in_order(k, o, after);
        }
        self
    }

    /// Merges `k` to `Place::Tab`, and if `target` is `Some((o, after))`, moves `k`
    /// before/after `o` in `self.order`.
    pub fn merge_to_tab(mut self, k: FpTab, target: Option<(FpTab, bool)>) -> Self {
        self.places[idx(k)] = Place::Tab;
        if let Some((o, after)) = target {
            self = self.move_in_order(k, o, after);
        }
        self
    }

    /// Flips side column `o` to the opposite side of the `Tab` anchor column:
    /// `Right -> Left` (after existing `Left` parts, or before `Tab` parts) and
    /// `Left -> Right` (before existing `Right` parts, or after `Tab` parts).
    pub fn flip_side_for_anchor(mut self, o: FpTab) -> Self {
        let mut v: Vec<FpTab> = self.order.into_iter().filter(|&x| x != o).collect();
        let at = match self.place(o) {
            Place::Right => {
                self.places[idx(o)] = Place::Left;
                v.iter()
                    .rposition(|&x| self.place(x) == Place::Left)
                    .map(|i| i + 1)
                    .or_else(|| v.iter().position(|&x| self.place(x) == Place::Tab))
                    .unwrap_or(0)
            }
            Place::Left => {
                self.places[idx(o)] = Place::Right;
                v.iter()
                    .position(|&x| self.place(x) == Place::Right)
                    .or_else(|| v.iter().rposition(|&x| self.place(x) == Place::Tab).map(|i| i + 1))
                    .unwrap_or(v.len())
            }
            Place::Tab | Place::Window => return self,
        };
        v.insert(at, o);
        self.order.copy_from_slice(&v);
        self
    }

    /// The parts on a side and the tab row's column (`center`) each get an
    /// equal share of `total`, the width of the Bottom View; a part not
    /// below its least width.
    pub fn shared(mut self, total: f32, sides: &[FpTab], center: bool) -> Self {
        let n = sides.len() + usize::from(center);
        if n == 0 || total <= 0.0 {
            return self;
        }
        let each = total / n as f32;
        for &k in sides {
            self.widths[idx(k)] = each.max(min_width(k)).clamp(MIN_SPLIT_W.min(min_width(k)), MAX_SPLIT_W);
        }
        self
    }

    /// The width of part `k` when it is on a side.
    pub fn width(&self, k: FpTab) -> f32 {
        self.widths[idx(k)]
    }

    /// One `key<TAB>value` line each.
    pub fn to_text(&self) -> String {
        let mut s = String::new();
        for k in KINDS {
            s += &format!("place.{}\t{}\n", key_of(k), self.place(k).key());
        }
        s += &format!("open\t{}\nbottom_h\t{}\n", key_of(self.open), self.bottom_h);
        for k in KINDS {
            s += &format!("split_w.{}\t{}\n", key_of(k), self.width(k));
        }
        let order: Vec<&str> = self.order.into_iter().map(key_of).collect();
        s += &format!("order\t{}\n", order.join(" "));
        s += &format!("left_w\t{}\nright_w\t{}\n", self.left_w, self.right_w);
        s
    }

    /// What `to_text` wrote; a line it cannot read keeps its default. An
    /// older file's `shown` and `float.*` lines are passed over, and its one
    /// `split_w` is the width of every part.
    pub fn from_text(text: &str) -> Self {
        let mut l = Layout::default();
        let kind = |s: &str| KINDS.into_iter().find(|&k| key_of(k) == s);
        let width = |v: &str| v.parse::<f32>().ok().map(|w| w.clamp(MIN_SPLIT_W, MAX_SPLIT_W));
        for line in text.lines() {
            let Some((key, v)) = line.split_once('\t') else { continue };
            if let Some(k) = key.strip_prefix("place.").and_then(kind) {
                if let Some(p) = Place::parse(v) {
                    l.places[idx(k)] = p;
                }
            } else if let Some(k) = key.strip_prefix("split_w.").and_then(kind) {
                if let Some(sw) = width(v) {
                    l.widths[idx(k)] = sw;
                }
            } else {
                match key {
                    "open" => l.open = kind(v).unwrap_or(l.open),
                    "bottom_h" => l.bottom_h = v.parse::<f32>().map_or(l.bottom_h, |h| h.clamp(MIN_BOTTOM_H, MAX_BOTTOM_H)),
                    "left_w" => l.left_w = v.parse::<f32>().map_or(l.left_w, |x| x.clamp(MIN_LEFT_DOCK_W, MAX_LEFT_DOCK_W)),
                    "right_w" => l.right_w = v.parse::<f32>().map_or(l.right_w, |x| x.clamp(MIN_RIGHT_DOCK_W, MAX_RIGHT_DOCK_W)),
                    "order" => {
                        let v: Vec<FpTab> = v.split(' ').filter_map(kind).collect();
                        if v.len() == 4 && KINDS.iter().all(|k| v.contains(k)) {
                            l.order.copy_from_slice(&v);
                        }
                    }
                    "split_w" => {
                        if let Some(sw) = width(v) {
                            l.widths = [sw; 4];
                        }
                    }
                    _ => {}
                }
            }
        }
        l
    }
}

pub fn layout_file() -> PathBuf {
    crate::config_file::path("bottom_view.tsv")
}

pub(super) fn load() -> Layout {
    std::fs::read_to_string(layout_file()).map_or_else(|_| Layout::default(), |t| Layout::from_text(&t))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_part_can_be_on_a_side() {
        let l = Layout::default().moved(FpTab::Inspector, Place::Left).moved(FpTab::Bookmarks, Place::Left);
        // Side by side in the tab row's order, the others stay.
        assert_eq!(l.on(Place::Left), vec![FpTab::Bookmarks, FpTab::Inspector]);
        let l = l.moved(FpTab::Terminal, Place::Right).moved(FpTab::Focus, Place::Right);
        assert_eq!((l.on(Place::Left).len(), l.on(Place::Right)), (2, vec![FpTab::Focus, FpTab::Terminal]));
        // A window is not a side; back to tab takes one off.
        let l = l.moved(FpTab::Bookmarks, Place::Window).moved(FpTab::Focus, Place::Tab);
        assert_eq!((l.on(Place::Left), l.on(Place::Right)), (vec![FpTab::Inspector], vec![FpTab::Terminal]));
    }

    #[test]
    fn parts_share_the_width_but_not_below_their_least() {
        let l = Layout::default().shared(1200.0, &[FpTab::Bookmarks, FpTab::Inspector], true);
        assert_eq!((l.width(FpTab::Bookmarks), l.width(FpTab::Inspector)), (400.0, 400.0));
        let l = Layout::default().shared(800.0, &[FpTab::Focus, FpTab::Inspector, FpTab::Bookmarks], true);
        assert_eq!((l.width(FpTab::Focus), l.width(FpTab::Inspector), l.width(FpTab::Bookmarks)), (360.0, 220.0, 260.0));
        assert_eq!(Layout::default().shared(0.0, &[FpTab::Focus], false), Layout::default());
    }

    #[test]
    fn a_part_dropped_beside_another_takes_its_side_and_that_spot() {
        let l = Layout::default().moved(FpTab::Focus, Place::Left).moved(FpTab::Bookmarks, Place::Left).moved(FpTab::Inspector, Place::Right);
        assert_eq!(l.on(Place::Left), vec![FpTab::Focus, FpTab::Bookmarks]);
        // Left of the Focus Tab: first on the Left.
        let l = l.beside(FpTab::Bookmarks, FpTab::Focus, false);
        assert_eq!(l.on(Place::Left), vec![FpTab::Bookmarks, FpTab::Focus]);
        // The Inspector right of the Bookmarks: from the Right to the Left, between them.
        let l = l.beside(FpTab::Inspector, FpTab::Bookmarks, true);
        assert_eq!((l.on(Place::Left), l.on(Place::Right)), (vec![FpTab::Bookmarks, FpTab::Inspector, FpTab::Focus], vec![]));
        // Beside itself: nothing changes. The order is kept in the file.
        assert_eq!(l.beside(FpTab::Focus, FpTab::Focus, true), l);
        assert_eq!(Layout::from_text(&l.to_text()), l);
        assert!(l.to_text().contains("order\tbookmarks inspector focus terminal"), "{}", l.to_text());
        // An order that is not all four parts once keeps the default.
        assert_eq!(Layout::from_text("order\tfocus focus inspector terminal\n").order, KINDS);
    }

    #[test]
    fn the_layout_reads_back_what_it_wrote() {
        let mut l = Layout::default().moved(FpTab::Terminal, Place::Window).moved(FpTab::Bookmarks, Place::Left);
        l.open = FpTab::Inspector;
        l.bottom_h = 222.0;
        l.widths[idx(FpTab::Bookmarks)] = 333.0;
        (l.left_w, l.right_w) = (300.0, 400.0);
        l = l.moved(FpTab::Inspector, Place::Left);
        assert_eq!(Layout::from_text(&l.to_text()), l);
        assert!(l.to_text().contains("place.bookmarks\tleft") && !l.to_text().contains("shown") && !l.to_text().contains("float"), "{}", l.to_text());
        let l = Layout::default().moved(FpTab::Inspector, Place::Right);
        assert_eq!(Layout::from_text(&l.to_text()), l);
    }

    #[test]
    fn an_older_file_reads_split_as_right_and_float_as_a_tab() {
        let l = Layout::from_text("place.focus\ttab\nplace.bookmarks\twindow\nplace.terminal\tsplit\nplace.inspector\tfloat\nopen\tfocus\nshown\ttrue\nbottom_h\t250\nsplit_w\t400\nfloat.inspector\t1 2 300 200\n");
        assert_eq!(l.places, [Place::Tab, Place::Window, Place::Right, Place::Tab]);
        assert_eq!((l.bottom_h, l.widths), (250.0, [400.0; 4]));
        // Written again: the new keys only.
        let t = l.to_text();
        assert!(t.contains("place.terminal\tright") && t.contains("place.inspector\ttab") && !t.contains("split\n") && !t.contains("float") && !t.contains("shown"), "{t}");
    }

    #[test]
    fn a_bad_line_keeps_its_default() {
        let d = Layout::default();
        let l = Layout::from_text("place.inspector\tsideways\nbottom_h\t5\nsplit_w\tx\nopen\tnope\n");
        assert_eq!(l.place(FpTab::Inspector), Place::Tab);
        assert_eq!(l.bottom_h, MIN_BOTTOM_H);
        assert_eq!(l.widths, d.widths);
        assert_eq!(l.open, FpTab::Focus);
        let two = Layout::from_text("place.focus\tleft\nplace.terminal\tsplit\nsplit_w.focus\t500\n");
        assert_eq!((two.place(FpTab::Focus), two.place(FpTab::Terminal)), (Place::Left, Place::Right));
        assert_eq!((two.width(FpTab::Focus), two.width(FpTab::Terminal)), (500.0, SPLIT_W));
    }

    #[test]
    fn swap_order_and_move_in_order_reorder_without_changing_places() {
        let base = Layout::default().moved(FpTab::Inspector, Place::Right);
        let swapped = base.swap_order(FpTab::Focus, FpTab::Terminal);
        assert_eq!(swapped.order, [FpTab::Terminal, FpTab::Bookmarks, FpTab::Focus, FpTab::Inspector]);
        assert_eq!(swapped.places, base.places);
        assert_eq!(swapped.swap_order(FpTab::Focus, FpTab::Focus), swapped);

        // Move Bookmarks after Terminal (without changing places).
        let moved_after = base.move_in_order(FpTab::Bookmarks, FpTab::Terminal, true);
        assert_eq!(moved_after.order, [FpTab::Focus, FpTab::Terminal, FpTab::Bookmarks, FpTab::Inspector]);
        assert_eq!(moved_after.places, base.places);

        // Move Inspector before Focus (Inspector keeps Place::Right).
        let moved_before = moved_after.move_in_order(FpTab::Inspector, FpTab::Focus, false);
        assert_eq!(moved_before.order, [FpTab::Inspector, FpTab::Focus, FpTab::Terminal, FpTab::Bookmarks]);
        assert_eq!(moved_before.place(FpTab::Inspector), Place::Right);
        assert_eq!(moved_before.move_in_order(FpTab::Focus, FpTab::Focus, true), moved_before);
    }

    #[test]
    fn detach_to_side_and_merge_to_tab_update_places_and_order() {
        let l = Layout::default()
            .detach_to_side(FpTab::Bookmarks, Place::Left, None)
            .detach_to_side(FpTab::Inspector, Place::Right, Some((FpTab::Terminal, true)));
        assert_eq!(l.place(FpTab::Bookmarks), Place::Left);
        assert_eq!(l.place(FpTab::Inspector), Place::Right);
        assert_eq!(l.order, [FpTab::Focus, FpTab::Bookmarks, FpTab::Terminal, FpTab::Inspector]);

        // Detach Terminal to Left before Bookmarks.
        let l = l.detach_to_side(FpTab::Terminal, Place::Left, Some((FpTab::Bookmarks, false)));
        assert_eq!(l.on(Place::Left), vec![FpTab::Terminal, FpTab::Bookmarks]);

        // Merge Terminal back to Tab after Focus.
        let l = l.merge_to_tab(FpTab::Terminal, Some((FpTab::Focus, true)));
        assert_eq!(l.place(FpTab::Terminal), Place::Tab);
        assert_eq!(l.order, [FpTab::Focus, FpTab::Terminal, FpTab::Bookmarks, FpTab::Inspector]);
        assert_eq!(l.on(Place::Left), vec![FpTab::Bookmarks]);

        // Merge Inspector back to Tab without changing order.
        let l = l.merge_to_tab(FpTab::Inspector, None);
        assert_eq!(l.place(FpTab::Inspector), Place::Tab);
        assert_eq!(l.order, [FpTab::Focus, FpTab::Terminal, FpTab::Bookmarks, FpTab::Inspector]);
    }

    #[test]
    fn flip_side_for_anchor_keeps_flipped_part_adjacent_to_tab() {
        // Sole Tab group: Focus. Existing Left: Bookmarks. Right: Terminal, Inspector.
        let l = Layout::default()
            .moved(FpTab::Bookmarks, Place::Left)
            .moved(FpTab::Terminal, Place::Right)
            .moved(FpTab::Inspector, Place::Right);

        // Flip Terminal (Right -> Left): goes after Bookmarks (last Left), immediately left of Tab.
        let l1 = l.flip_side_for_anchor(FpTab::Terminal);
        assert_eq!(l1.place(FpTab::Terminal), Place::Left);
        assert_eq!(l1.on(Place::Left), vec![FpTab::Bookmarks, FpTab::Terminal]);
        assert_eq!(l1.on(Place::Right), vec![FpTab::Inspector]);

        // Flip Bookmarks (Left -> Right): goes before Inspector (first Right), immediately right of Tab.
        let l2 = l1.flip_side_for_anchor(FpTab::Bookmarks);
        assert_eq!(l2.place(FpTab::Bookmarks), Place::Right);
        assert_eq!(l2.on(Place::Left), vec![FpTab::Terminal]);
        assert_eq!(l2.on(Place::Right), vec![FpTab::Bookmarks, FpTab::Inspector]);

        // Flipping when no other parts exist on the target side: places adjacent to Tab.
        let solo_right = Layout::default().moved(FpTab::Inspector, Place::Right);
        let flipped_left = solo_right.flip_side_for_anchor(FpTab::Inspector);
        assert_eq!(flipped_left.place(FpTab::Inspector), Place::Left);
        assert_eq!(flipped_left.order, [FpTab::Inspector, FpTab::Focus, FpTab::Bookmarks, FpTab::Terminal]);

        let flipped_back = flipped_left.flip_side_for_anchor(FpTab::Inspector);
        assert_eq!(flipped_back.place(FpTab::Inspector), Place::Right);
        assert_eq!(flipped_back.order, [FpTab::Focus, FpTab::Bookmarks, FpTab::Terminal, FpTab::Inspector]);

        // Non-side parts are no-ops.
        let with_win = flipped_back.moved(FpTab::Terminal, Place::Window);
        assert_eq!(with_win.flip_side_for_anchor(FpTab::Focus), with_win);
        assert_eq!(with_win.flip_side_for_anchor(FpTab::Terminal), with_win);
    }

    #[test]
    fn order_and_places_round_trip_through_tsv_text() {
        let l = Layout::default()
            .swap_order(FpTab::Focus, FpTab::Inspector)
            .detach_to_side(FpTab::Bookmarks, Place::Left, Some((FpTab::Inspector, false)))
            .detach_to_side(FpTab::Terminal, Place::Right, Some((FpTab::Focus, true)))
            .merge_to_tab(FpTab::Bookmarks, Some((FpTab::Terminal, true)));
        let text = l.to_text();
        let parsed = Layout::from_text(&text);
        assert_eq!(parsed.order, l.order);
        assert_eq!(parsed.places, l.places);
        assert_eq!(parsed, l);
    }
}
