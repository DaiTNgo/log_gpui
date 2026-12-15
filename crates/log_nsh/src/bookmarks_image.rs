//! The picture of the Bookmarks tab, for Export…: the cards of the list as
//! the tab draws them (head with number, note, file : lines, time and Δt;
//! each line with its number in the file, its Syntax Color and its Markers
//! and Text Highlights; a "⋯" between lines that are not next to each other;
//! "no longer held" for a line that left the Live Window), without what only
//! a pointer uses (⋮⋮, + Add lines, ×, ↑ More above, ↓ More below, the
//! Target Bookmark's border). A line too long is cut with "…" where the card
//! cuts it; the Markdown beside the picture has it whole.
//!
//! The engine draws no view into an image, so the list is laid out again here
//! from the same data the tab is built from: the rows of [`crate::bookmarks::items`],
//! the same sizes and colors, [`crate::marks::range_in`] and
//! [`crate::marks::card_time_in`] for the head, [`crate::file::spans_of`] and
//! the Markers and Text Highlights (`paint_of`) laid over the text by
//! [`crate::layers::layer`], as a card line does. The layout is a list of
//! drawing steps ([`Op`]) worked out from a text measurer, so it is tested
//! without a screen; [`painter`] turns it into a `Painter`, which the engine
//! renders to a PNG ([`render`]) where the platform can.

use crate::bookmarks::{CARD_ONE_ROW_W, GAP_ROW_H, LINE_NO_W, NOTE_INSET, Part, items};
use crate::kit::{MONO, SANS, alpha, font, pal, radius, size, sp, spaced};
use crate::layers::{Span, layer};
use crate::marks::{Bookmark, card_time_in, range_in};
use crate::state::SharedSpace;
use nsh_core::prelude::*;

/// The width of a picture, in points: wide enough for a head of one row and
/// a good part of a log line, whatever width the tab has on the screen.
pub const PICTURE_W: f32 = 960.0;

/// Pixels per point of a picture.
pub const SCALE: f32 = 2.0;

/// The tallest a picture is, in points (16 384 pixels at [`SCALE`], the most
/// the platform makes of a side).
const MAX_H: f32 = 8192.0;

/// A picture holds at most this many pixels (the platform's 64 MP, with room).
const MAX_PIXELS: f32 = 56.0 * 1024.0 * 1024.0;

/// What a row of the picture shows.
#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    /// A card's head: its number, note, file, range (": 88–90"), time and Δt, agent.
    Head { k: usize, note: String, file: String, range: String, time: String, by: Option<String> },
    /// A line that left the Live Window: the number it had.
    Gone { num: usize },
    /// A line held: its number in the file, stored text, Markers and Text
    /// Highlights (bytes, colors), and whether its card has the × slot.
    Line { num: usize, text: String, paint: Vec<Span>, can_x: bool },
    /// "⋯".
    Gap,
    /// The card's bottom edge.
    End,
}

/// The rows of the tab for `list`, each with its card's number, as the tab
/// builds them (no gap opened, no Target Bookmark); `paint` gives a row's
/// Markers and Text Highlights (`Ws::paint_of`). Blocking: it reads the lines.
pub fn rows(sp: &SharedSpace, list: &[Bookmark], paint: impl Fn(usize, &str) -> Vec<Span>) -> Vec<(usize, Row)> {
    let one_file = sp.space.files.len() == 1;
    let file_of = |r: usize| sp.space.place(r).map(|(g, _)| g);
    let mut out = Vec::new();
    for item in items(list, None, &[], one_file, file_of) {
        let k = item.card.k;
        let row = match item.part {
            Part::Head { .. } => {
                let b = &list[k - 1];
                let (file, lo, hi) = range_in(sp, b);
                let range = if hi != lo { format!(": {}–{}", spaced(lo), spaced(hi)) } else { format!(": {}", spaced(lo)) };
                Row::Head { k, note: b.note.clone(), file, range, time: card_time_in(sp, b), by: b.by.clone() }
            }
            Part::Gone { line, .. } => Row::Gone { num: line },
            Part::Line { row, can_x, .. } => {
                let text = sp.space.raw(row).map(|(t, _)| t.to_string()).unwrap_or_default();
                let num = sp.space.place(row).map_or(row + 1, |(_, l)| l + 1);
                let paint = paint(row, &text);
                Row::Line { num, text, paint, can_x }
            }
            Part::Gap { .. } => Row::Gap,
            Part::End => Row::End,
            // Buttons: not in a picture.
            Part::Above | Part::Below => continue,
        };
        out.push((k, row));
    }
    out
}

/// One step of drawing, in points from the picture's top left; colors are RGB.
#[derive(Clone, Debug, PartialEq)]
pub enum Op {
    /// A filled rectangle (`radius` rounds its corners).
    Fill { x: f32, y: f32, w: f32, h: f32, color: u32, radius: f32 },
    /// A 1 pt outline inside the rectangle.
    Stroke { x: f32, y: f32, w: f32, h: f32, color: u32, radius: f32 },
    /// A 1 pt horizontal rule.
    Rule { x1: f32, x2: f32, y: f32, color: u32 },
    /// What follows, up to the matching [`Op::Unclip`], is cut to the rectangle.
    Clip { x: f32, y: f32, w: f32, h: f32 },
    Unclip,
    /// Text on one line, `y` its middle, from `x` or ending at it (`right`);
    /// `alpha` fades it (a line no longer held).
    Text { x: f32, y: f32, text: String, font: String, color: u32, right: bool, alpha: f32 },
}

/// One image: its size in points and what is drawn in it.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub width: f32,
    pub height: f32,
    pub ops: Vec<Op>,
}

impl Picture {
    /// The text it draws, in order (the test that it shows what the tab shows).
    #[cfg(test)]
    pub fn texts(&self) -> Vec<&str> {
        self.ops.iter().filter_map(|o| if let Op::Text { text, .. } = o { Some(text.as_str()) } else { None }).collect()
    }
}

/// A font as the canvas's CSS shorthand takes it ("italic 600 12px "IBM Plex Mono", Menlo").
fn font_css(weight: u16, italic: bool, size: f32, family: &str) -> String {
    let family: Vec<String> = family.split(',').map(|f| f.trim()).map(|f| if f.contains(' ') { format!("\"{f}\"") } else { f.to_string() }).collect();
    format!("{}{weight} {size}px {}", if italic { "italic " } else { "" }, family.join(", "))
}

fn mono_css(size: f32) -> String {
    font_css(font::weight::NORMAL, false, size, MONO)
}

/// The bytes of `text` that fit `avail` points in `font` with "…" after
/// them, as `truncate()` cuts a line; the whole text and no "…" when it fits.
fn fit(text: &str, avail: f32, font: &str, measure: &dyn Fn(&str, &str) -> f32) -> (usize, bool) {
    if measure(font, text) <= avail {
        return (text.len(), false);
    }
    let ellipsis = measure(font, "…");
    let starts: Vec<usize> = text.char_indices().map(|(i, _)| i).collect();
    // `lo` characters fit with the "…"; `hi` (all of them) do not.
    let (mut lo, mut hi) = (0, starts.len());
    while hi - lo > 1 {
        let mid = (lo + hi) / 2;
        if measure(font, &text[..starts[mid]]) + ellipsis <= avail {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    (starts[lo], true)
}

/// `text` cut to `avail` points with "…" when it is longer.
fn ellipsized(text: &str, avail: f32, font: &str, measure: &dyn Fn(&str, &str) -> f32) -> String {
    match fit(text, avail, font, measure) {
        (_, false) => text.to_string(),
        (end, true) => format!("{}…", &text[..end]),
    }
}

// ----- sizes: the tab's own -----------------------------------------------------

/// A card's bottom edge: its padding and its 1 pt border.
const END_H: f32 = sp::XXS + 1.0;

/// A head's height: its top and bottom borders and one row, or two.
fn head_h(narrow: bool) -> f32 {
    1.0 + size::FIELD_H + if narrow { size::ROW_H } else { 0.0 } + 1.0
}

fn row_h(row: &Row) -> f32 {
    match row {
        Row::Line { .. } | Row::Gone { .. } => size::BTN_XS,
        Row::Gap => GAP_ROW_H,
        Row::Head { .. } | Row::End => 0.0,
    }
}

/// A card, or the part of a big one that makes a picture of its own.
struct Block<'a> {
    head: &'a Row,
    lines: Vec<&'a Row>,
}

impl Block<'_> {
    fn height(&self, narrow: bool) -> f32 {
        head_h(narrow) + self.lines.iter().map(|r| row_h(r)).sum::<f32>() + END_H
    }
}

/// The pictures of `rows` at `width` points: cards in order, as many to a
/// picture as fit under the platform's limit; a card taller than a picture is
/// cut between lines, each part with the head again. `measure(font, text)`
/// is the width of `text` in the canvas font `font`.
pub fn pictures(rows: &[(usize, Row)], width: f32, measure: &dyn Fn(&str, &str) -> f32) -> Vec<Picture> {
    let narrow = width - 2.0 * sp::XL < CARD_ONE_ROW_W;
    let max_h = MAX_H.min(MAX_PIXELS / (SCALE * SCALE * width));
    let mut cards: Vec<Block> = Vec::new();
    for (_, row) in rows {
        match row {
            Row::Head { .. } => cards.push(Block { head: row, lines: Vec::new() }),
            Row::End => {}
            _ => {
                if let Some(c) = cards.last_mut() {
                    c.lines.push(row);
                }
            }
        }
    }
    // A card too tall for a picture is cut between lines.
    let room = max_h - sp::MD - head_h(narrow) - END_H - sp::LG;
    let mut blocks: Vec<Block> = Vec::new();
    for card in cards {
        let mut part = Block { head: card.head, lines: Vec::new() };
        let mut used = 0.0;
        for line in card.lines {
            if used + row_h(line) > room && !part.lines.is_empty() {
                blocks.push(std::mem::replace(&mut part, Block { head: card.head, lines: Vec::new() }));
                used = 0.0;
            }
            used += row_h(line);
            part.lines.push(line);
        }
        blocks.push(part);
    }
    // Blocks into pictures, in order.
    let mut out = Vec::new();
    let mut group: Vec<Block> = Vec::new();
    let mut used = 0.0;
    for block in blocks {
        let h = sp::MD + block.height(narrow);
        if !group.is_empty() && used + h + sp::LG > max_h {
            out.push(draw(std::mem::take(&mut group), width, narrow, measure));
            used = 0.0;
        }
        used += h;
        group.push(block);
    }
    if !group.is_empty() {
        out.push(draw(group, width, narrow, measure));
    }
    out
}

/// One picture of the cards `blocks`.
fn draw(blocks: Vec<Block>, width: f32, narrow: bool, measure: &dyn Fn(&str, &str) -> f32) -> Picture {
    let mut ops = vec![];
    let cw = width - 2.0 * sp::XL;
    let cx = sp::XL;
    let mut y = 0.0;
    for block in &blocks {
        y += sp::MD;
        let h = block.height(narrow);
        ops.push(Op::Stroke { x: cx, y, w: cw, h, color: pal::CELL_LINE.get(), radius: radius::MD });
        let Row::Head { k, note, file, range, time, by } = block.head else { continue };
        head_ops(&mut ops, cx, y + 1.0, cw, narrow, &HeadText { k: *k, note, file, range, time, by: by.as_deref() }, measure);
        let mut at = y + head_h(narrow);
        for row in &block.lines {
            match row {
                Row::Line { num, text, paint, can_x } => line_ops(&mut ops, cx, cw, at, *num, text, paint, *can_x, measure),
                Row::Gone { num } => gone_ops(&mut ops, cx, at, *num),
                Row::Gap => ops.push(Op::Text { x: cx + 1.0 + LINE_NO_W, y: at + GAP_ROW_H / 2.0, text: "⋯".into(), font: mono_css(font::MONO), color: pal::FAINT.get(), right: false, alpha: 1.0 }),
                Row::Head { .. } | Row::End => {}
            }
            at += row_h(row);
        }
        y += h;
    }
    let height = y + sp::LG;
    ops.insert(0, Op::Fill { x: 0.0, y: 0.0, w: width, h: height, color: pal::BG.get(), radius: 0.0 });
    Picture { width, height, ops }
}

struct HeadText<'a> {
    k: usize,
    note: &'a str,
    file: &'a str,
    range: &'a str,
    time: &'a str,
    by: Option<&'a str>,
}

/// A card's head, its box starting at (`cx`, `top`) inside the card's top border.
fn head_ops(ops: &mut Vec<Op>, cx: f32, top: f32, cw: f32, narrow: bool, h: &HeadText, measure: &dyn Fn(&str, &str) -> f32) {
    let inner_l = cx + 1.0 + sp::MD;
    let inner_r = cx + cw - 1.0 - sp::MD;
    let mid = top + size::FIELD_H / 2.0;
    let number_font = font_css(font::weight::BOLD, false, font::MONO, MONO);
    let number = h.k.to_string();
    let number_w = measure(&number_font, &number);
    ops.push(Op::Text { x: inner_l, y: mid, text: number, font: number_font, color: pal::ACCENT.get(), right: false, alpha: 1.0 });
    let after_number = inner_l + number_w + sp::MD;

    // File, range, time and the agent that made it: one run, from the right edge.
    let place_font = mono_css(font::SM);
    let agent_font = font_css(font::weight::NORMAL, false, font::SM, SANS);
    let mut parts: Vec<(String, String, u32)> = vec![(h.file.to_string(), place_font.clone(), pal::SYN_IDENT.get()), (h.range.to_string(), place_font.clone(), pal::MUTED.get()), (h.time.to_string(), place_font.clone(), pal::FAINT.get())];
    if let Some(agent) = h.by {
        parts.push((agent.to_string(), agent_font, pal::FAINT.get()));
    }
    parts.retain(|(t, _, _)| !t.is_empty());
    let gaps = sp::MD * parts.len().saturating_sub(1) as f32;
    // A place cannot take more than the room beside the number (narrow) or
    // 60 % of the head (wide, where the note takes the rest): its file is cut first.
    let room = if narrow { inner_r - after_number } else { (inner_r - after_number) * 0.6 };
    let others: f32 = parts.iter().skip(1).map(|(t, f, _)| measure(f, t)).sum::<f32>() + gaps;
    if let Some(first) = parts.first_mut() {
        if measure(&first.1, &first.0) + others > room {
            first.0 = ellipsized(&first.0, (room - others).max(0.0), &first.1, measure);
        }
    }
    let widths: Vec<f32> = parts.iter().map(|(t, f, _)| measure(f, t)).collect();
    let place_w = widths.iter().sum::<f32>() + gaps;
    let mut x = inner_r - place_w;
    for ((text, font, color), w) in parts.into_iter().zip(widths) {
        ops.push(Op::Text { x, y: mid, text, font, color, right: false, alpha: 1.0 });
        x += w + sp::MD;
    }

    // The note: one row with the rest, or a row of its own under the head's.
    let note_font = font_css(font::weight::NORMAL, false, font::MD, SANS);
    let (note_x, note_y, note_r) = if narrow { (cx + 1.0 + NOTE_INSET, top + size::FIELD_H + size::ROW_H / 2.0, inner_r) } else { (after_number, mid, inner_r - place_w - sp::MD) };
    if !h.note.is_empty() && note_r > note_x {
        ops.push(Op::Clip { x: note_x, y: note_y - size::FIELD_H / 2.0, w: note_r - note_x, h: size::FIELD_H });
        ops.push(Op::Text { x: note_x, y: note_y, text: h.note.to_string(), font: note_font, color: pal::FG.get(), right: false, alpha: 1.0 });
        ops.push(Op::Unclip);
    }
    let bottom = top + size::FIELD_H + if narrow { size::ROW_H } else { 0.0 };
    ops.push(Op::Rule { x1: cx + 1.0, x2: cx + cw - 1.0, y: bottom, color: pal::LINE_SOFT.get() });
}

/// A line held: its number, then its text cut where the card cuts it, with
/// Syntax Color for the text and Markers and Text Highlights behind it.
#[allow(clippy::too_many_arguments)]
fn line_ops(ops: &mut Vec<Op>, cx: f32, cw: f32, top: f32, num: usize, text: &str, paint: &[Span], can_x: bool, measure: &dyn Fn(&str, &str) -> f32) {
    let mid = top + size::BTN_XS / 2.0;
    ops.push(Op::Text { x: cx + 1.0 + LINE_NO_W - sp::LG, y: mid, text: spaced(num), font: mono_css(font::CAP), color: pal::GHOST.get(), right: true, alpha: 1.0 });
    let text_x = cx + 1.0 + LINE_NO_W;
    let avail = cw - 2.0 - LINE_NO_W - if can_x { size::BTN_XS } else { 0.0 };
    let mono = mono_css(font::MONO);
    let (end, cut) = fit(text, avail, &mono, measure);
    let syn: Vec<Span> = crate::file::spans_of(text).into_iter().map(|s| (s.start..s.end, s.color)).collect();
    let mut x = text_x;
    for seg in layer(text, 0..end, &[&syn, paint]) {
        let piece = &text[seg.range.clone()];
        let w = measure(&mono, piece);
        if let Some(bg) = seg.on[1] {
            ops.push(Op::Fill { x, y: mid - 8.0, w, h: 16.0, color: bg, radius: 0.0 });
        }
        ops.push(Op::Text { x, y: mid, text: piece.to_string(), font: mono.clone(), color: seg.on[0].unwrap_or(pal::SYN_TEXT.get()), right: false, alpha: 1.0 });
        x += w;
    }
    if cut {
        ops.push(Op::Text { x, y: mid, text: "…".into(), font: mono, color: pal::SYN_TEXT.get(), right: false, alpha: 1.0 });
    }
}

/// A line that left the Live Window: its number and "no longer held", faded.
fn gone_ops(ops: &mut Vec<Op>, cx: f32, top: f32, num: usize) {
    let mid = top + size::BTN_XS / 2.0;
    ops.push(Op::Text { x: cx + 1.0 + LINE_NO_W - sp::LG, y: mid, text: spaced(num), font: mono_css(font::CAP), color: pal::GHOST.get(), right: true, alpha: alpha::DISABLED });
    ops.push(Op::Text { x: cx + 1.0 + LINE_NO_W, y: mid, text: "no longer held".into(), font: font_css(font::weight::NORMAL, true, font::MONO, SANS), color: pal::FAINT.get(), right: false, alpha: alpha::DISABLED });
}

// ----- to the engine ----------------------------------------------------------

fn bounds(x: f32, y: f32, w: f32, h: f32) -> Bounds<Points> {
    Bounds { origin: Point { x: px(x), y: px(y) }, size: Size { width: px(w), height: px(h) } }
}

/// `picture` as the engine's drawing.
pub fn painter(picture: &Picture) -> nsh_core::element::Painter {
    use nsh_core::canvas::{CanvasTextAlign, CanvasTextBaseline};
    let mut g = nsh_core::element::Painter::new().text_baseline(CanvasTextBaseline::Middle);
    for op in &picture.ops {
        g = match op {
            Op::Fill { x, y, w, h, color, radius } => {
                let g = g.fill_color(rgb(*color));
                if *radius > 0.0 { g.begin_path().round_rect(bounds(*x, *y, *w, *h), px(*radius)).fill() } else { g.fill_rect(*x, *y, *w, *h) }
            }
            Op::Stroke { x, y, w, h, color, radius } => g.stroke_color(rgb(*color)).line_width(1.0).begin_path().round_rect(bounds(x + 0.5, y + 0.5, w - 1.0, h - 1.0), px(*radius)).stroke(),
            Op::Rule { x1, x2, y, color } => g.fill_color(rgb(*color)).fill_rect(*x1, *y, x2 - x1, 1.0),
            Op::Clip { x, y, w, h } => g.save().begin_path().rect(bounds(*x, *y, *w, *h)).clip(),
            Op::Unclip => g.restore(),
            Op::Text { x, y, text, font, color, right, alpha } => g
                .global_alpha(*alpha)
                .font(font)
                .fill_color(rgb(*color))
                .text_align(if *right { CanvasTextAlign::Right } else { CanvasTextAlign::Left })
                .fill_text(text, *x, *y)
                .global_alpha(1.0),
        };
    }
    g
}

/// The PNG of each picture, in order; the first failure (the platform draws
/// no image, the image is too big, it took too long) is the error.
pub async fn render(pictures: &[Picture]) -> Result<Vec<Vec<u8>>, String> {
    let mut options = nsh_core::canvas::render::RenderOptions::default();
    options.scale = Some(SCALE);
    let mut out = Vec::new();
    for p in pictures {
        let size = Size { width: px(p.width), height: px(p.height) };
        match painter(p).render(size, options).await {
            Ok(bytes) => out.push(bytes),
            Err(e) => return Err(e.code().map(str::to_string).unwrap_or_else(|| format!("{e:?}"))),
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every character 7 points wide, as a monospace font is.
    fn mono(_: &str, text: &str) -> f32 {
        text.chars().count() as f32 * 7.0
    }

    fn head(k: usize, note: &str) -> (usize, Row) {
        (k, Row::Head { k, note: note.into(), file: "api.log".into(), range: ": 88–90".into(), time: "10:02:12 · 0.8 s".into(), by: None })
    }

    fn line(k: usize, num: usize, text: &str) -> (usize, Row) {
        (k, Row::Line { num, text: text.into(), paint: Vec::new(), can_x: true })
    }

    #[test]
    fn a_line_is_cut_with_an_ellipsis_where_it_does_not_fit() {
        let f = "12px mono";
        assert_eq!(fit("short", 100.0, f, &mono), (5, false));
        // 10 characters fit in 70 points with room for "…": 9 of them.
        assert_eq!(fit("abcdefghijklmnop", 70.0, f, &mono), (9, true));
        assert_eq!(ellipsized("abcdefghijklmnop", 70.0, f, &mono), "abcdefghi…");
        // A character is never split.
        assert_eq!(ellipsized("éééééééééé", 50.0, f, &mono), "ééééééé…".replacen("ééééééé", "éééééé", 1));
    }

    #[test]
    fn the_picture_draws_what_the_card_shows_and_no_button() {
        let rows = vec![head(1, "the gateway fails"), line(1, 88, "2026-12-08 10:02:12.101 INFO call"), (1, Row::Gone { num: 89 }), (1, Row::Gap), line(1, 91, "2026-12-08 10:02:12.903 ERROR 502"), (1, Row::End)];
        let pics = pictures(&rows, PICTURE_W, &mono);
        assert_eq!(pics.len(), 1);
        // A line is drawn in pieces (Syntax Color): its pieces joined are its text.
        let texts = pics[0].texts();
        assert_eq!(texts.concat(), "1api.log: 88–9010:02:12 · 0.8 sthe gateway fails882026-12-08 10:02:12.101 INFO call89no longer held⋯912026-12-08 10:02:12.903 ERROR 502");
        for button in ["×", "+ Add lines", "↑ More above", "↓ More below", "Adding here"] {
            assert!(!texts.contains(&button), "{button}");
        }
        assert_eq!(pics[0].width, PICTURE_W);
    }

    #[test]
    fn a_long_line_is_cut_and_the_x_slot_takes_room_only_with_two_lines_or_more() {
        let long = "x".repeat(400);
        let cut = |can_x: bool| {
            let rows = vec![head(1, ""), (1, Row::Line { num: 1, text: long.clone(), paint: Vec::new(), can_x }), (1, Row::End)];
            let t = pictures(&rows, PICTURE_W, &mono)[0].texts().iter().map(|s| s.to_string()).collect::<Vec<_>>();
            t.iter().filter(|s| s.starts_with('x')).map(|s| s.chars().count()).sum::<usize>()
        };
        // Width 936 − 2 − 56 = 878 points: 125 characters, one for the "…"; the × slot takes 20 points off.
        assert_eq!(cut(false), 125 - 1);
        assert_eq!(cut(true), 122 - 1);
    }

    #[test]
    fn markers_color_the_text_behind_it() {
        let paint: Vec<Span> = vec![(4..9, 0xFF8800)];
        let rows = vec![head(1, ""), (1, Row::Line { num: 1, text: "the order=1042 failed".into(), paint, can_x: false }), (1, Row::End)];
        let p = &pictures(&rows, PICTURE_W, &mono)[0];
        let behind: Vec<&Op> = p.ops.iter().filter(|o| matches!(o, Op::Fill { color: 0xFF8800, .. })).collect();
        assert_eq!(behind.len(), 1, "one stretch painted: {behind:?}");
        let Op::Fill { x, w, .. } = behind[0] else { unreachable!() };
        // Starts after "the " (4 characters) from the text column; 5 characters wide.
        assert_eq!((*x, *w), (sp::XL + 1.0 + LINE_NO_W + 4.0 * 7.0, 5.0 * 7.0));
    }

    #[test]
    fn a_narrow_head_takes_two_rows_with_the_note_under_it() {
        let rows = vec![head(1, "why"), line(1, 1, "a"), (1, Row::End)];
        let wide = &pictures(&rows, 700.0, &mono)[0];
        let narrow = &pictures(&rows, 500.0, &mono)[0];
        assert_eq!(narrow.height - wide.height, size::ROW_H);
        let note_x = |p: &Picture| p.ops.iter().find_map(|o| if let Op::Text { x, text, .. } = o { (text == "why").then_some(*x) } else { None });
        assert_eq!(note_x(narrow), Some(sp::XL + 1.0 + NOTE_INSET));
    }

    #[test]
    fn a_list_taller_than_a_picture_is_cut_between_cards_and_a_big_card_between_lines() {
        // Cards of 100 lines (2 000 points): four fit in 8 192, the fifth goes to the next picture.
        let mut rows = Vec::new();
        for k in 1..=5 {
            rows.push(head(k, "n"));
            rows.extend((0..100).map(|i| line(k, i + 1, "text")));
            rows.push((k, Row::End));
        }
        let pics = pictures(&rows, PICTURE_W, &mono);
        assert_eq!(pics.len(), 2);
        assert!(pics.iter().all(|p| p.height <= MAX_H), "{:?}", pics.iter().map(|p| p.height).collect::<Vec<_>>());
        let cards = |p: &Picture| p.texts().iter().filter(|t| **t == "api.log").count();
        assert_eq!(pics.iter().map(cards).collect::<Vec<_>>(), [4, 1], "card 5 starts the second picture");
        // One card of 500 lines (10 000 points): cut between lines, the head again at the top of each part.
        let mut big = vec![head(1, "why")];
        big.extend((0..500).map(|i| line(1, i + 1, "text")));
        big.push((1, Row::End));
        let pics = pictures(&big, PICTURE_W, &mono);
        assert_eq!(pics.len(), 2);
        assert!(pics.iter().all(|p| p.height <= MAX_H));
        assert!(pics.iter().all(|p| p.texts().contains(&"why")), "the head leads every part");
        let lines: usize = pics.iter().map(|p| p.texts().iter().filter(|t| **t == "text").count()).sum();
        assert_eq!(lines, 500);
    }

    const API: &str = "2026-12-08 10:00:00.000 INFO [DB] open\n\
2026-12-08 10:00:01.000 INFO [API] request\n\
2026-12-08 10:00:01.240 ERROR [DB] query failed\n\
    at db.Pool.run\n\
2026-12-08 10:00:01.252 WARN [API] slow\n";

    fn shared() -> SharedSpace {
        use crate::space::{Reading, Space, SpaceFile};
        let files = vec![SpaceFile::read("api.log".to_string(), "api.log".into(), log_core::space_view::ParsedFile::from_text(API))];
        SharedSpace { id: 1, space: std::sync::Arc::new(Space::of_read("s".into(), files, Reading::default(), 4, 2)), part: None }
    }

    #[test]
    fn the_rows_are_the_tabs_rows_without_its_buttons() {
        let sp = shared();
        // Card 1: lines 2 and 5 of the file (rows 1 and 4, "⋯" between them) and one that left the Live Window.
        let mut one = Bookmark::new(1, 1, vec![1, 4], "why".into(), 1, None);
        one.gone = vec![crate::marks::Gone { file: 0, seq: 0, line: 9, name: "api.log".into() }].into();
        let two = Bookmark::new(2, 1, vec![0], String::new(), 1, Some("Claude Code".into()));
        let got = rows(&sp, &[one, two], |n, _| if n == 4 { vec![(0..4, 0xFF8800)] } else { Vec::new() });
        let head = |k: usize, note: &str, range: &str, time: &str, by: Option<&str>| Row::Head { k, note: note.into(), file: "api.log".into(), range: range.into(), time: time.into(), by: by.map(String::from) };
        let held = |num: usize, text: &str, paint: Vec<Span>, can_x: bool| Row::Line { num, text: text.into(), paint, can_x };
        assert_eq!(
            got,
            vec![
                (1, head(1, "why", ": 2–9", "10:00:01 · 252 ms", None)),
                (1, Row::Gone { num: 9 }),
                (1, held(2, "2026-12-08 10:00:01.000 INFO [API] request", Vec::new(), true)),
                (1, Row::Gap),
                (1, held(5, "2026-12-08 10:00:01.252 WARN [API] slow", vec![(0..4, 0xFF8800)], true)),
                (1, Row::End),
                (2, head(2, "", ": 1", "10:00:00", Some("Claude Code"))),
                (2, held(1, "2026-12-08 10:00:00.000 INFO [DB] open", Vec::new(), false)),
                (2, Row::End),
            ]
        );
    }

    #[test]
    fn fonts_are_css_the_canvas_reads() {
        for f in [mono_css(12.0), font_css(700, false, 12.0, MONO), font_css(400, true, 12.0, SANS)] {
            assert!(nsh_core::canvas::CanvasFont::parse(&f).is_some(), "{f}");
        }
    }
}
