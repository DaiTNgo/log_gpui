use crate::keymap::ShortcutExt as _;
use crate::app::AppView;
use crate::app::selection_menu::{MenuItem, items};
use crate::keymap::Command;
use crate::palette::{HighlightColor, Tone};
use gpui::{App, Entity, InteractiveElement as _, ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, div, px};
use gpui_component::kbd::Kbd;
use gpui_component::menu::{PopupMenu, PopupMenuItem};
use gpui_component::{ActiveTheme as _, h_flex};

pub use crate::app::selection_menu::condition_label;

/// The menu: what it offers and its labels are the view-model's
/// (`log_core::ui_model::view::selection_menu::items`); this draws them.
pub fn selection_menu(menu: PopupMenu, view: &Entity<AppView>, cx: &App) -> PopupMenu {
    let this = view.read(cx);
    let Some(target) = this.model.view.selection_menu.clone() else { return menu };
    let colors = this.bar_colors();
    let tone = if cx.theme().is_dark() { Tone::Dark } else { Tone::Light };
    let color_keys = this.model.settings.keymap.shortcuts(Command::ColorSelection).first().map(|s| s.keystroke());
    let filter_custom = target.cell.as_ref().map(|c| this.filters_as_custom(&c.column, c.whole));

    let mut menu = menu.min_w(px(240.0));
    for item in items(&target, filter_custom) {
        let v = view.clone();
        let label = item.label();
        menu = match item {
            MenuItem::Separator => menu.separator(),
            MenuItem::Copy => menu.item(PopupMenuItem::new(label).on_click(move |_, _, app| v.update(app, |this, cx| this.menu_copy(cx)))),
            MenuItem::MarkHere => menu.item(swatch_row("sel-mark", label.into(), &colors, tone, view, |this, color, cx| {
                this.menu_mark_here(color, cx)
            })),
            MenuItem::HighlightEverywhere => {
                menu.item(swatch_row("sel-everywhere", label.into(), &colors, tone, view, |this, color, cx| {
                    this.menu_highlight_everywhere(color, cx)
                }))
            }
            MenuItem::ColorBar => {
                let color_keys = color_keys.clone();
                let label: SharedString = label.into();
                menu.item(
                    PopupMenuItem::element(move |_, _| {
                        h_flex().w_full().justify_between().gap_4().child(label.clone()).children(color_keys.clone().map(Kbd::new))
                    })
                    .on_click(move |_, _, app| v.update(app, |this, cx| this.menu_open_color_bar(cx))),
                )
            }
            MenuItem::ShowOnly { .. } => menu.item(PopupMenuItem::new(label).on_click(move |_, _, app| v.update(app, |this, cx| this.menu_filter(false, cx)))),
            MenuItem::Hide { .. } => menu.item(PopupMenuItem::new(label).on_click(move |_, _, app| v.update(app, |this, cx| this.menu_filter(true, cx)))),
            MenuItem::HighlightRows { .. } => {
                menu.item(PopupMenuItem::new(label).on_click(move |_, _, app| v.update(app, |this, cx| this.menu_highlight_rows(cx))))
            }
            MenuItem::ChangeMarkerColor => {
                menu.item(PopupMenuItem::new(label).on_click(move |_, _, app| v.update(app, |this, cx| this.menu_recolor_marker(cx))))
            }
            MenuItem::RemoveMarker => {
                menu.item(PopupMenuItem::new(label).on_click(move |_, _, app| v.update(app, |this, cx| this.menu_remove_marker(cx))))
            }
            MenuItem::ChangeHighlightColor => {
                menu.item(PopupMenuItem::new(label).on_click(move |_, _, app| v.update(app, |this, cx| this.menu_recolor_highlight(cx))))
            }
            MenuItem::RemoveHighlight => {
                menu.item(PopupMenuItem::new(label).on_click(move |_, _, app| v.update(app, |this, cx| this.menu_remove_highlight(cx))))
            }
        };
    }
    menu
}

/// A row of the menu: a label and the colors to pick. Clicking a color runs
/// `apply` with it; the menu then closes.
fn swatch_row(
    id: &'static str,
    label: SharedString,
    colors: &[HighlightColor],
    tone: Tone,
    view: &Entity<AppView>,
    apply: fn(&mut AppView, HighlightColor, &mut gpui::Context<AppView>),
) -> PopupMenuItem {
    let colors = colors.to_vec();
    let view = view.clone();
    PopupMenuItem::element(move |_, _| {
        let mut swatches = h_flex().gap_1();
        for (i, color) in colors.iter().enumerate() {
            let (v, pick) = (view.clone(), color.clone());
            swatches = swatches.child(
                div()
                    .id(gpui::ElementId::Name(format!("{id}-{i}").into()))
                    .size(px(14.0))
                    .rounded(px(3.0))
                    .border_1()
                    .border_color(gpui::black().opacity(0.25))
                    .bg(gpui::rgb(color.rgb(tone)))
                    .cursor_pointer()
                    // The row then closes the menu.
                    .on_click(move |_, _, app| v.update(app, |this, cx| apply(this, pick.clone(), cx))),
            );
        }
        h_flex().w_full().justify_between().gap_4().child(label.clone()).child(swatches)
    })
}
