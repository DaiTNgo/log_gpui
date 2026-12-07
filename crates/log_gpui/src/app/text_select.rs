//! Logic: selecting text with the mouse across cells and rows of the Parsed
//! View, scrolling by itself when the pointer leaves the canvas, and copying
//! the stored text of the selection.

use super::AppView;
use crate::text_selection::TextPos;
use log_core::ui_model::view::text_select::{
    AUTOSCROLL_INTERVAL, autoscroll_next_row, autoscroll_offset_x, autoscroll_toward, row_at_y,
};
use log_core::ui_model::viewport::{Point as VPoint, Rect as VRect};
use crate::ui::canvas::horizontal_scroll_x;
use crate::ui::cells::{Hit, byte_for_hit, hit_cell};
use gpui::{Context, Pixels, Point, ScrollStrategy, Window, point, px};

impl AppView {
    /// Where a pointer at window position `at` is in the rows: the row (kept
    /// inside the rows shown) and the byte of its stored line. `None` when
    /// there are no rows.
    pub fn text_pos_at(&self, at: Point<Pixels>, window: &Window, cx: &gpui::App) -> Option<(TextPos, Hit)> {
        let total = self.model.workspace.view.len();
        let bounds = self.canvas_bounds.get();
        let scroll = self.scroll_handle.0.borrow().base_handle.offset();
        let row_h = self.text_scale().row_height();
        let y = f32::from(at.y - bounds.origin.y) - f32::from(scroll.y);
        let row = row_at_y(y, row_h, total)?;
        let x = f32::from(at.x - bounds.origin.x);
        let hit = hit_cell(&self.model.settings.column_layout, x, f32::from(horizontal_scroll_x(&self.scroll_handle)));
        let entry = self.rows().get(self.row_at(row)?)?;
        let font_size = self.text_scale().font_size();
        let byte = byte_for_hit(&entry, hit, |text, x| {
            crate::ui::mono::index_for_x(text, x, font_size, window, cx)
        });
        Some((TextPos::new(row, byte), hit))
    }

    pub fn start_text_selection(&mut self, at: Point<Pixels>, window: &Window, cx: &mut Context<Self>) {
        self.model.query.color_bar = None;
        self.model.focus.pane_selection = None;
        let pos = self.text_pos_at(at, window, cx).map(|(pos, _)| pos);
        self.model.view.start_text_selection(pos);
        cx.notify();
    }

    pub fn drag_text_selection(&mut self, at: Point<Pixels>, window: &Window, cx: &mut Context<Self>) {
        if !self.model.view.selecting {
            return;
        }
        let pos = self.text_pos_at(at, window, cx).map(|(pos, _)| pos);
        self.model.view.drag_text_selection(pos);
        self.autoscroll_toward(at);
        self.ensure_autoscroll(window, cx);
        cx.notify();
    }

    /// The mouse button was released: a drag leaves a selection, a plain
    /// click leaves none. No color bar opens: the Selection Menu offers it.
    pub fn finish_text_selection(&mut self, cx: &mut Context<Self>) {
        if self.model.view.finish_text_selection() {
            cx.notify();
        }
    }

    pub fn clear_text_selection(&mut self, cx: &mut Context<Self>) {
        if self.model.view.text_selection.is_some() || self.model.query.color_bar.is_some() {
            self.model.view.text_selection = None;
            self.model.view.selecting = false;
            self.model.query.color_bar = None;
            cx.notify();
        }
    }

    /// Which way the canvas should scroll by itself for a pointer at `at`:
    /// `(horizontal, vertical)` each -1, 0 or 1.
    fn autoscroll_toward(&mut self, at: Point<Pixels>) {
        let b = self.canvas_bounds.get();
        let canvas = VRect::new(f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.width), f32::from(b.size.height));
        let sticky = self.model.settings.column_layout.sticky_partition_width();
        let dir = autoscroll_toward(VPoint::new(f32::from(at.x), f32::from(at.y)), canvas, sticky);
        self.model.view.autoscroll_dir = dir;
        self.autoscroll_pointer = at;
    }

    /// While a drag is past an edge, keep scrolling and extending the
    /// selection even when the pointer does not move.
    fn ensure_autoscroll(&mut self, window: &Window, cx: &mut Context<Self>) {
        let dir = self.model.view.autoscroll_dir;
        if !self.model.view.set_autoscroll(dir) {
            return;
        }
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(AUTOSCROLL_INTERVAL).await;
                let keep_going = this
                    .update_in(cx, |this, window, cx| {
                        if !this.model.view.autoscroll_tick() {
                            return false;
                        }
                        this.step_autoscroll(window, cx);
                        true
                    })
                    .unwrap_or(false);
                if !keep_going {
                    break;
                }
            }
        })
        .detach();
    }

    fn step_autoscroll(&mut self, window: &Window, cx: &mut Context<Self>) {
        let (dx, dy) = self.model.view.autoscroll_dir;
        let total = self.model.workspace.view.len();
        if dy != 0 && total > 0 {
            // Scroll a row at a time by moving to the row past the edge.
            let (pos, _) = self.text_pos_at(self.autoscroll_pointer, window, cx).unzip();
            if let Some(pos) = pos {
                let next = autoscroll_next_row(pos.row, dy, total);
                self.scroll_handle.scroll_to_item(next, ScrollStrategy::Nearest);
            }
        }
        if dx != 0 {
            let handle = self.scroll_handle.0.borrow().base_handle.clone();
            let offset = handle.offset();
            let max = handle.max_offset();
            let x = autoscroll_offset_x(f32::from(offset.x), f32::from(max.x), dx);
            handle.set_offset(point(px(x), offset.y));
        }
        if let (Some((pos, _)), Some(sel)) = (self.text_pos_at(self.autoscroll_pointer, window, cx), self.model.view.text_selection.as_mut()) {
            sel.move_head(pos);
        }
        cx.notify();
    }

    /// The stored text of the selection, one line per row shown. A row a
    /// Filter hides is not among the rows shown, so it is not copied.
    pub fn selected_text(&self) -> Option<String> {
        self.model.selected_text()
    }

    /// ⌘C in the Parsed View.
    pub fn copy_text_selection(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = self.selected_text() {
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
        }
    }
}
