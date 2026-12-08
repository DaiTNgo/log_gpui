//! UI: the floating bar of colors that follows a selection, with the
//! Highlight Palette and the color picker one click away.

use super::AppView;
use super::highlights_panel::swatch;
use crate::app::color::{ColorBar, ColorTarget, MarkScope, short_text};
use crate::palette::{HighlightColor, Hue, Shade, Tone};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    Context, ElementId, InteractiveElement, IntoElement, MouseButton, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::color_picker::ColorPicker;
use gpui_component::{ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::assets::IconName;

impl AppView {
    fn bar_swatch(&self, id: String, color: &HighlightColor, tone: Tone, size: f32, cx: &mut Context<Self>) -> gpui::AnyElement {
        let pick = color.clone();
        let hover = color.clone();
        let paints_selection = self.model.query.color_bar.as_ref().is_some_and(|b| b.paints_selection());
        swatch(ElementId::from(id), color, tone, size)
            .on_hover(cx.listener(move |this, hovered: &bool, _window, cx| {
                this.preview_bar_color(hovered.then(|| hover.clone()), cx)
            }))
            .on_click(cx.listener(move |this, event: &gpui::ClickEvent, _window, cx| {
                this.apply_bar_color(pick.clone(), event.modifiers().alt, cx)
            }))
            .when(paints_selection, |s| {
                s.tooltip(|window, cx| {
                    gpui_component::tooltip::Tooltip::new("Alt+click: highlight everywhere").build(window, cx)
                })
            })
            .into_any_element()
    }

    /// "This line only" | "Everywhere “text” · N": where a color for the
    /// selection goes.
    fn render_scope_toggle(&self, bar: &ColorBar, cx: &mut Context<Self>) -> gpui::AnyElement {
        let text = self.bar_everywhere_text();
        let everywhere_label = match (&text, bar.count) {
            (Some(t), Some(n)) => format!("Everywhere “{}” · {n}", short_text(t, 24)),
            (Some(t), None) => format!("Everywhere “{}”", short_text(t, 24)),
            (None, _) => "Everywhere".to_string(),
        };
        let can_everywhere = text.is_some();
        let everywhere = Button::new("bar-scope-everywhere")
            .outline()
            .xsmall()
            .label(everywhere_label)
            .selected(bar.scope == MarkScope::Everywhere)
            .disabled(!can_everywhere)
            .on_click(cx.listener(|this, _, _window, cx| this.set_bar_scope(MarkScope::Everywhere, cx)));
        let everywhere = if can_everywhere {
            everywhere.into_any_element()
        } else {
            div()
                .id("bar-scope-everywhere-tip")
                .child(everywhere)
                .tooltip(|window, cx| {
                    gpui_component::tooltip::Tooltip::new("Select text within one line").build(window, cx)
                })
                .into_any_element()
        };
        h_flex()
            .gap_1()
            .child(
                Button::new("bar-scope-line")
                    .outline()
                    .xsmall()
                    .label("This line only")
                    .selected(bar.scope == MarkScope::Line)
                    .on_click(cx.listener(|this, _, _window, cx| this.set_bar_scope(MarkScope::Line, cx))),
            )
            .child(everywhere)
            .into_any_element()
    }

    /// The 30 palette cells, ten hues across and three shades down, and the
    /// Recent row above them.
    fn render_palette_grid(&self, bar: &ColorBar, cx: &mut Context<Self>) -> gpui::AnyElement {
        let tone = self.tone(cx);
        let _ = bar;
        let recent: Vec<HighlightColor> = self
            .active_project()
            .map(|p| p.recent_colors.colors().to_vec())
            .unwrap_or_default();
        let mut grid = v_flex().gap_1();
        if !recent.is_empty() {
            let mut row = h_flex().gap_1().items_center();
            row = row.child(div().w(px(46.0)).text_xs().text_color(cx.theme().muted_foreground).child("Recent"));
            for (i, c) in recent.iter().enumerate() {
                row = row.child(self.bar_swatch(format!("recent-{i}"), c, tone, 18.0, cx));
            }
            grid = grid.child(row);
        }
        for (si, shade) in Shade::ALL.into_iter().enumerate() {
            let mut row = h_flex().gap_1().items_center();
            for (hi, hue) in Hue::ALL.into_iter().enumerate() {
                let color = HighlightColor::palette(hue, shade);
                row = row.child(self.bar_swatch(format!("cell-{si}-{hi}"), &color, tone, 18.0, cx));
            }
            grid = grid.child(row);
        }
        grid.into_any_element()
    }

    /// The bar, or `None` when it is closed.
    pub(super) fn render_color_bar(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let bar = self.model.query.color_bar.clone()?;
        let tone = self.tone(cx);
        let is_rule = matches!(bar.target, ColorTarget::Rule(_));
        let recolor_removal = match &bar.target {
            ColorTarget::RecolorMarker { row, byte } => Some((Some((*row, *byte)), None)),
            ColorTarget::RawRecolor { file_id, line, line_text, byte } => {
                Some((None, Some((file_id.clone(), *line, line_text.clone(), *byte))))
            }
            _ => None,
        };
        let highlight_removal = match &bar.target {
            ColorTarget::RecolorTextHighlight { key, .. } => Some(key.clone()),
            _ => None,
        };

        let mut swatches = h_flex().gap_1().items_center();
        if !is_rule {
            for (i, c) in self.bar_colors().iter().enumerate() {
                swatches = swatches.child(self.bar_swatch(format!("bar-{i}"), c, tone, 20.0, cx));
            }
            swatches = swatches
                .child(
                    Button::new("bar-palette")
                        .ghost()
                        .xsmall()
                        .label("Palette")
                        .selected(bar.palette_open)
                        .on_click(cx.listener(|this, _, _window, cx| this.toggle_palette_open(cx))),
                )
                .child(ColorPicker::new(&self.color_picker).small());
            if let Some((parsed, raw)) = recolor_removal {
                swatches = swatches.child(
                    Button::new("bar-remove")
                        .ghost()
                        .xsmall()
                        .icon(IconName::Close)
                        .label("Remove")
                        .on_click(cx.listener(move |this, _, _window, cx| {
                            match (&parsed, &raw) {
                                (Some((row, byte)), _) => this.remove_marker_under(*row, *byte, cx),
                                (_, Some((file, line, text, byte))) => this.remove_raw_marker(file, *line, text, *byte, cx),
                                _ => {}
                            }
                            this.model.query.color_bar = None;
                            cx.notify();
                        })),
                );
            }
            if let Some(key) = highlight_removal {
                swatches = swatches.child(
                    Button::new("bar-remove-highlight")
                        .ghost()
                        .xsmall()
                        .icon(IconName::Close)
                        .label("Remove highlight")
                        .on_click(cx.listener(move |this, _, _window, cx| {
                            this.model.query.color_bar = None;
                            this.remove_text_highlight(&key, cx);
                        })),
                );
            }
        }
        let scope = bar.paints_selection().then(|| self.render_scope_toggle(&bar, cx));

        let theme = cx.theme();
        let mut panel = v_flex()
            .id("color-bar")
            .gap_2()
            .p_2()
            .rounded_lg()
            .border_1()
            .border_color(theme.border)
            .bg(theme.popover)
            .shadow_lg()
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .children(scope)
            .child(swatches);
        if is_rule || bar.palette_open {
            panel = panel.child(self.render_palette_grid(&bar, cx));
        }
        if is_rule {
            panel = panel
                .child(ColorPicker::new(&self.color_picker).small())
                .child(
                    Button::new("bar-close")
                        .ghost()
                        .xsmall()
                        .label("Close")
                        .on_click(cx.listener(|this, _, _window, cx| this.close_color_bar(cx))),
                );
        }
        // Anchored at the pointer and pushed back inside the window, so a bar
        // opened near an edge is not clipped.
        let anchored = gpui::anchored()
            .position(super::super::selection_menu::bar_pos(bar.pos) + gpui::point(px(0.0), px(14.0)))
            .snap_to_window_with_margin(px(8.0))
            .child(panel);
        Some(gpui::deferred(anchored).with_priority(10).into_any_element())
    }
}
