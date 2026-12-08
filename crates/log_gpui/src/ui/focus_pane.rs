//! The Focus Pane: the lines the open Focus Tab lists, under the view and both
//! sidebars. A strip of tabs and the Focus Find field on top, then one row per
//! stored line with its number, Level Marker, Source File name, Markers and
//! the paint of Search, Focus Find and (in the Parsed View) Highlight Rules.

use crate::app::AppView;
use crate::app::raw::RawSection;
use crate::density::TextScale;
use crate::focus::{FocusFind, FocusPaneNotice, FocusRow};
use crate::highlight::RowPaint;
use crate::marker::{TextMarker, level_marker};
use crate::model::{LogEntry, LogLevel};
use crate::palette::Weight;
use crate::search_expr::Matcher;
use crate::text_selection::TextSelection;
use crate::ui::canvas::{
    CanvasColors, CellCtx, SearchPaint, find_phrase_fills, flat_paints, render_text_cell, search_paints,
    search_phrase_fills, shared_search_paints,
};
use crate::ui::cells::TextCell;
use gpui::prelude::FluentBuilder as _;
use gpui::{
    Bounds, ElementId, InteractiveElement, IntoElement, ListHorizontalSizingBehavior, MouseButton,
    ParentElement, Pixels, StatefulInteractiveElement, Styled, UniformListScrollHandle, div, px,
    uniform_list,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::input::{Input, InputState};
use gpui_component::popover::Popover;
use gpui_component::scroll::ScrollableElement as _;
use gpui_component::tag::Tag;
use gpui_component::{ActiveTheme as _, Icon, Selectable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::assets::IconName;
use std::collections::HashMap;
use std::sync::Arc;

/// Width of the line number, the Level Marker and the Source File name.
const NUMBER_WIDTH: f32 = 64.0;
const LEVEL_WIDTH: f32 = 24.0;
const SOURCE_WIDTH: f32 = 120.0;
/// Space before the text of a row.
const TEXT_PADDING: f32 = 8.0;
pub const TAB_STRIP_HEIGHT: f32 = 32.0;
/// Height of the collapsed pane: its strip of tabs and the border above.
pub const COLLAPSED_HEIGHT: f32 = TAB_STRIP_HEIGHT + 1.0;

/// Where the pane reads the text of its rows from.
pub enum PaneSource {
    Parsed {
        paints: Arc<crate::highlight::RowPaints>,
    },
    Raw {
        sections: Arc<Vec<RawSection>>,
        /// The Markers of each file by line (1-based), by `file_id`.
        markers: Arc<HashMap<String, HashMap<usize, Vec<TextMarker>>>>,
    },
}

/// One tab of the strip.
pub struct PaneTab {
    pub label: String,
    pub active: bool,
}

/// Where the pane is drawn.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PaneMode {
    /// Under the main window, at a height of its own.
    Docked,
    /// Filling a Focus Window, with the Search field of the open tab on top.
    Window,
}

pub struct PaneState<'a> {
    pub view: gpui::Entity<AppView>,
    pub mode: PaneMode,
    /// The Search field shown in a Focus Window.
    pub search_input: Option<&'a gpui::Entity<InputState>>,
    pub height: f32,
    /// Collapsed, the pane is just its strip of tabs.
    pub expanded: bool,
    pub tabs: Vec<PaneTab>,
    pub can_close: bool,
    pub find_input: &'a gpui::Entity<InputState>,
    pub find: &'a FocusFind,
    /// Recent Find expressions of the Project, newest first.
    pub find_history: Vec<String>,
    /// Search Highlight is on (the toggle's state).
    pub search_highlight: bool,
    /// Phrase colors are on (the Settings toggle): the Phrase chips show.
    pub phrase_colors: bool,
    /// The matcher whose Matches the rows paint: none while Search
    /// Highlight is off.
    pub search_matcher: Option<Matcher>,
    pub rows: Arc<Vec<FocusRow>>,
    pub source: PaneSource,
    /// Index in `rows` of the current line, when the tab lists it.
    pub selected: Option<usize>,
    /// Source File names are shown (a Log Space of several files).
    pub show_source: bool,
    /// Text of the empty pane, when there is nothing to list.
    pub notice: Option<FocusPaneNotice>,
    pub density: TextScale,
    pub colors: CanvasColors,
    pub scroll_handle: &'a UniformListScrollHandle,
    pub selection: Option<TextSelection>,
    pub bounds_sink: std::rc::Rc<std::cell::Cell<Bounds<Pixels>>>,
    /// Index in `rows` of the widest row. Computed by the caller: the pane
    /// renders inside the AppView's own render, so it must not read it back.
    pub longest: usize,
    /// In the Parsed View, the view's columns: the pane shows the same ones,
    /// in the same order and widths, under their names. `None` in the
    /// Raw View, where the pane shows each raw line.
    pub columns: Option<&'a crate::column::ColumnLayoutState>,
}

/// Width taken by the cells before the text of a row.
pub fn text_offset(parsed: bool, show_source: bool) -> f32 {
    NUMBER_WIDTH
        + if parsed { LEVEL_WIDTH } else { 0.0 }
        + if show_source { SOURCE_WIDTH } else { 0.0 }
        + TEXT_PADDING
}

pub struct FocusPane;

impl FocusPane {
    pub fn render(state: PaneState, cx: &mut gpui::App) -> gpui::AnyElement {
        let height = state.height;
        let pane_bg = state.colors.background;
        let theme = cx.theme();
        let (border, muted, bg, fg) = (theme.border, theme.muted_foreground, theme.background, theme.foreground);
        let tab_active_bg = theme.list_active;

        let mut strip = h_flex().gap_1().items_center().min_w(px(0.0));
        let can_close = state.can_close;
        for (i, tab) in state.tabs.iter().enumerate() {
            let (v_open, v_close) = (state.view.clone(), state.view.clone());
            strip = strip.child(
                h_flex()
                    .id(ElementId::from(("focus-tab", i)))
                    .h(px(24.0))
                    .px_2()
                    .gap_1()
                    .items_center()
                    .rounded_md()
                    .cursor_pointer()
                    .text_xs()
                    .when(tab.active, |this| this.bg(tab_active_bg).font_weight(gpui::FontWeight::SEMIBOLD))
                    .when(!tab.active, |this| this.text_color(muted))
                    .child(tab.label.clone())
                    .when(can_close, |this| {
                        this.child(
                            div()
                                .id(ElementId::from(("focus-tab-close", i)))
                                .flex()
                                .items_center()
                                .rounded_sm()
                                .child(Icon::new(IconName::Close).size_3())
                                .on_click(move |_, _window, cx| {
                                    cx.stop_propagation();
                                    v_close.update(cx, |this, cx| this.close_focus_tab(i, cx));
                                }),
                        )
                    })
                    .on_click(move |_, _window, cx| {
                        v_open.update(cx, |this, cx| this.switch_focus_tab(i, cx));
                    }),
            );
        }
        let v_add = state.view.clone();
        strip = strip.child(
            Button::new("focus-tab-add")
                .ghost()
                .xsmall()
                .icon(IconName::Plus)
                .on_click(move |_, window, cx| {
                    v_add.update(cx, |this, cx| this.add_focus_tab(window, cx));
                }),
        );

        let find_layers = {
            let search_keys = state.search_matcher.as_ref().map(Matcher::phrase_keys).unwrap_or_default();
            let text = state.find_input.read(cx).value();
            crate::ui::phrase_chips::focus_field_layers(
                &text,
                Some(&search_keys),
                state.colors.tone(),
                state.phrase_colors,
                &state.view,
                state.mode == PaneMode::Window,
                state.find_input.clone(),
                "find-phrase",
            )
        };
        let (find_under, find_over) = find_layers.unzip();
        let find_label = state.find.label();
        let find_error = state.find.parse_error.is_some();
        let (v_prev, v_next, v_hide) = (state.view.clone(), state.view.clone(), state.view.clone());
        let v_detach = state.view.clone();
        let v_filter = state.view.clone();
        let find_filtering = state.find.find_filter_narrows();
        let find_filter_on = state.find.find_filter;
        let v_highlight = state.view.clone();
        let search_highlight = state.search_highlight;
        let v_keys = state.view.clone();
        let history_button = (!state.find_history.is_empty())
            .then(|| find_history_button(state.find_history.clone(), state.view.clone()));
        let find_box = h_flex()
            .gap_1()
            .items_center()
            .flex_shrink_0()
            .child(
                h_flex()
                    .w(px(240.0))
                    .h(px(24.0))
                    .px_2()
                    .gap_1()
                    .items_center()
                    .rounded_md()
                    .border_1()
                    .border_color(if find_error { cx.theme().danger } else { border })
                    .bg(bg)
                    // ↑/↓ in an empty field step through the Recent Find
                    // expressions; Escape goes back to what was typed.
                    .capture_key_down(move |event, _window, cx| {
                        let m = event.keystroke.modifiers;
                        if m.platform || m.control || m.alt || m.shift {
                            return;
                        }
                        let taken = v_keys.update(cx, |this, cx| match event.keystroke.key.as_str() {
                            "up" => this.step_find_history(true, cx),
                            "down" => this.step_find_history(false, cx),
                            "escape" => this.leave_find_history(cx),
                            _ => false,
                        });
                        if taken {
                            cx.stop_propagation();
                        }
                    })
                    .child(Icon::new(IconName::Search).size_3().text_color(muted))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .relative()
                            .children(find_under)
                            .child(
                                Input::new(state.find_input)
                                    .appearance(false)
                                    .bordered(false)
                                    .focus_bordered(false)
                                    .h(px(22.0)),
                            )
                            .children(find_over),
                    )
                    .children(history_button)
                    .when(find_error, |this| this.child(Tag::danger().child("!"))),
            )
            .child(
                Button::new("focus-find-prev")
                    .ghost()
                    .xsmall()
                    .icon(IconName::ChevronUp)
                    .on_click(move |_, _w, cx| v_prev.update(cx, |this, cx| this.focus_find_prev(cx))),
            )
            .child(
                Button::new("focus-find-next")
                    .ghost()
                    .xsmall()
                    .icon(IconName::ChevronDown)
                    .on_click(move |_, _w, cx| v_next.update(cx, |this, cx| this.focus_find_next(cx))),
            )
            .child(
                Button::new("focus-find-filter")
                    .ghost()
                    .xsmall()
                    .icon(IconName::Funnel)
                    .selected(find_filtering)
                    .tooltip(if find_filter_on {
                        "Find Filter: show all lines"
                    } else {
                        "Find Filter: list only the lines found"
                    })
                    .on_click(move |_, _w, cx| v_filter.update(cx, |this, cx| this.toggle_find_filter(cx))),
            )
            // Room for "99999/99999" so the buttons don't shift as counts grow
            .child(
                div()
                    .flex_none()
                    .min_w(px(76.0))
                    .whitespace_nowrap()
                    .text_xs()
                    .text_color(muted)
                    .child(find_label),
            )
            .child(
                Button::new("focus-copy-lines")
                    .ghost()
                    .xsmall()
                    .icon(IconName::Copy)
                    .tooltip("Copy all lines")
                    .on_click({
                        let view = state.view.clone();
                        move |_, _w, cx| view.update(cx, |this, cx| this.copy_focus_pane_lines(cx))
                    }),
            )
            .child(
                Button::new("focus-save-lines")
                    .ghost()
                    .xsmall()
                    .icon(gpui_kit::assets::IconName::Download)
                    .tooltip("Save lines as…")
                    .on_click({
                        let view = state.view.clone();
                        move |_, _w, cx| view.update(cx, |this, cx| this.save_focus_pane_lines(cx))
                    }),
            )
            .child(
                Button::new("focus-search-highlight")
                    .ghost()
                    .xsmall()
                    .icon(IconName::Highlighter)
                    .selected(search_highlight)
                    .tooltip(if search_highlight { "Hide Search Highlight" } else { "Show Search Highlight" })
                    .on_click(move |_, _w, cx| v_highlight.update(cx, |this, cx| this.toggle_search_highlight(cx))),
            )
            .map(|this| match state.mode {
                PaneMode::Docked => this
                    .child(
                        Button::new("focus-pane-detach")
                            .ghost()
                            .xsmall()
                            .icon(IconName::ExternalLink)
                            .tooltip("Move to window")
                            .on_click(move |_, window, cx| {
                                v_detach.update(cx, |this, cx| this.move_focus_to_window(window, cx))
                            }),
                    )
                    .child(
                        Button::new("focus-pane-collapse")
                            .ghost()
                            .xsmall()
                            .icon(if state.expanded { IconName::ChevronDown } else { IconName::ChevronUp })
                            .on_click(move |_, _w, cx| v_hide.update(cx, |this, cx| this.toggle_focus_pane(cx))),
                    ),
                PaneMode::Window => this.child(
                    Button::new("focus-pane-back")
                        .ghost()
                        .xsmall()
                        .icon(IconName::PictureInPicture2)
                        .tooltip("Move back")
                        .on_click(move |_, window, cx| {
                            v_detach.update(cx, |this, cx| this.move_focus_back(window, cx))
                        }),
                ),
            });

        let header = h_flex()
            .w_full()
            .h(px(TAB_STRIP_HEIGHT))
            .px_2()
            .gap_2()
            .items_center()
            .flex_shrink_0()
            .border_b_1()
            .border_color(border)
            .when_some(state.search_input.filter(|_| state.mode == PaneMode::Window), |this, input| {
                let text = input.read(cx).value();
                let (under, over) = crate::ui::phrase_chips::focus_field_layers(
                    &text,
                    None,
                    state.colors.tone(),
                    state.phrase_colors,
                    &state.view,
                    true,
                    input.clone(),
                    "focus-search-phrase",
                )
                .unzip();
                this.child(
                    h_flex()
                        .w(px(280.0))
                        .h(px(24.0))
                        .px_2()
                        .gap_1()
                        .items_center()
                        .flex_shrink_0()
                        .rounded_md()
                        .border_1()
                        .border_color(border)
                        .bg(bg)
                        .child(Icon::new(IconName::Search).size_3().text_color(muted))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .relative()
                                .children(under)
                                .child(Input::new(input).appearance(false).bordered(false).focus_bordered(false).h(px(22.0)))
                                .children(over),
                        ),
                )
            })
            .child(div().flex_1().min_w(px(0.0)).overflow_hidden().child(strip))
            .child(find_box);

        let window_mode = state.mode == PaneMode::Window;
        let expanded = state.expanded || window_mode;
        let body = if !expanded {
            div().into_any_element()
        } else if state.rows.is_empty() {
            match &state.notice {
                Some(notice) => {
                    let v_clear = state.view.clone();
                    v_flex()
                        .flex_1()
                        .items_center()
                        .justify_center()
                        .gap_1()
                        .child(div().text_sm().text_color(if *notice == FocusPaneNotice::Hint {
                            muted
                        } else {
                            cx.theme().foreground
                        }).child(notice.title()))
                        .when_some(notice.detail(), |this, detail| {
                            this.child(div().text_xs().text_color(muted).child(detail))
                        })
                        .when_some(
                            match notice {
                                FocusPaneNotice::UnreadColumn { key, can_turn_on, .. } => Some((key.clone(), *can_turn_on)),
                                _ => None,
                            },
                            |this, (key, can_turn_on)| {
                                let (v_remove, v_on) = (state.view.clone(), state.view.clone());
                                let on_key = key.clone();
                                this.child(
                                    h_flex()
                                        .gap_2()
                                        .pt_1()
                                        .child(Button::new("focus-pane-remove-condition").small().label("Remove condition").on_click(
                                            move |_, _w, cx| v_remove.update(cx, |this, cx| this.filter_clear_column(&key, cx)),
                                        ))
                                        .when(can_turn_on, |d| {
                                            d.child(
                                                Button::new("focus-pane-turn-on").small().primary().label("Turn column back on").on_click(
                                                    move |_, _w, cx| v_on.update(cx, |this, cx| this.turn_column_back_on(&on_key, cx)),
                                                ),
                                            )
                                        }),
                                )
                            },
                        )
                        .when(notice.offers_clear_filter(), |this| {
                            this.child(
                                Button::new("focus-pane-clear-filter")
                                    .small()
                                    .label("Clear Filter")
                                    .on_click(move |_, _w, cx| {
                                        v_clear.update(cx, |this, cx| this.filter_clear_all(cx))
                                    }),
                            )
                        })
                        .into_any_element()
                }
                None => div().flex_1().into_any_element(),
            }
        } else {
            Self::render_rows(state, cx)
        };

        div()
            .id("focus-pane")
            .w_full()
            .map(|this| {
                if window_mode {
                    this.size_full()
                } else {
                    this.h(px(if expanded { height } else { COLLAPSED_HEIGHT })).flex_shrink_0().border_t_1()
                }
            })
            .flex()
            .flex_col()
            .bg(pane_bg)
            .text_color(fg)
            .border_color(border)
            .child(header)
            .child(body)
            .into_any_element()
    }

    fn render_rows(state: PaneState, _cx: &mut gpui::App) -> gpui::AnyElement {
        // The widest row sets the width the list scrolls to. The rows are
        // read from the view, never copied.
        let longest = state.longest;
        let count = state.rows.len();
        let scroll_handle = state.scroll_handle.clone();
        let alt_handle = state.scroll_handle.clone();
        let bounds_sink = state.bounds_sink.clone();
        let view = state.view.clone();
        let (v_down, v_move, v_up, v_up_out) = (view.clone(), view.clone(), view.clone(), view);
        let header = state.columns.map(|layout| render_column_header(layout, &scroll_handle, &state.colors));
        let env = PaneRows {
            columns: state.columns.is_some(),
            view: state.view.clone(),
            rows: state.rows,
            source: state.source,
            selected: state.selected,
            search_matcher: state.search_matcher,
            show_source: state.show_source,
            colors: state.colors,
            selection: state.selection,
            row_height: state.density.row_height(),
            font_size: state.density.font_size(),
        };
        let list = uniform_list("focus_pane_list", count, move |range, _window, cx| {
            let mono_font = cx.theme().mono_font_family.clone();
            let this = env.view.read(cx);
            range.filter_map(|i| env.row(i, this, &mono_font)).collect::<Vec<_>>()
        })
        .size_full()
        .with_width_from_item(Some(longest))
        .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
        .track_scroll(state.scroll_handle);

        let container = div()
            .id("focus_pane_container")
            .flex_1()
            .min_w(px(0.0))
            .h_full()
            .overflow_hidden()
            .relative()
            .horizontal_scrollbar(&scroll_handle)
            .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                v_down.update(cx, |this, cx| this.start_pane_selection(event.position, window, cx));
            })
            .on_mouse_move(move |event, window, cx| {
                if event.pressed_button == Some(MouseButton::Left) {
                    v_move.update(cx, |this, cx| this.drag_pane_selection(event.position, window, cx));
                }
            })
            .on_mouse_up(MouseButton::Left, move |event, window, cx| {
                v_up.update(cx, |this, cx| this.finish_pane_selection(event.position, window, cx));
            })
            .on_mouse_up_out(MouseButton::Left, move |event, window, cx| {
                v_up_out.update(cx, |this, cx| this.finish_pane_selection(event.position, window, cx));
            })
            .child(
                gpui::canvas(
                    |bounds, _, _| bounds,
                    move |bounds, _, window, _| {
                        bounds_sink.set(bounds);
                        crate::ui::canvas::boost_scroll_with_alt(&alt_handle, bounds, window);
                    },
                )
                    .absolute()
                    .size_full(),
            )
            .child(list);

        // The vertical scrollbar has its own column at the far right, so it never covers the rows.
        let body = div()
            .flex_1()
            .min_h(px(0.0))
            .flex()
            .flex_row()
            .child(container)
            .child(
                div().w(px(12.0)).h_full().flex_shrink_0().relative().child(
                    div().absolute().inset_0().child(
                        gpui_component::scroll::Scrollbar::new(&scroll_handle)
                            .id("focus-pane-vscrollbar")
                            .axis(gpui_component::scroll::ScrollbarAxis::Vertical)
                            .viewport_from_layout()
                            .styles(|styles| styles.thumb(|t| t.min_length(px(120.0)))),
                    ),
                ),
            )
            .into_any_element();
        match header {
            Some(header) => gpui_component::v_flex()
                .flex_1()
                .min_h(px(0.0))
                .child(header)
                .child(body)
                .into_any_element(),
            None => body,
        }
    }
}

/// The paint of one line of the pane: Search Matches and Focus Find finds.
pub struct MatchPaints {
    pub search: Vec<SearchPaint>,
    pub find: Vec<SearchPaint>,
}

/// The paint of the Search Matches and Focus Find finds of `line`. With
/// Phrase colors on, both are painted per Phrase with the same colors the
/// Canvas uses, and a Phrase in both expressions has one color in Search and
/// in Focus Find (Focus Find takes Search's hue for it);
/// off, Search uses the single Match color and Focus Find its own.
pub fn match_paints(
    line: &str,
    search: Option<&Matcher>,
    find: &FocusFind,
    phrase_colors: bool,
    colors: &CanvasColors,
) -> MatchPaints {
    let tone = colors.tone();
    let search_ranges = match search {
        Some(m) if m.is_match(line) => m.find_phrase_ranges(line),
        _ => Vec::new(),
    };
    let find_ranges = find.find_phrase_ranges(line);
    if !phrase_colors {
        return MatchPaints {
            search: shared_search_paints(&search_ranges, colors.search),
            find: flat_paints(&find_ranges, colors.find.opacity(crate::search_color::FIND_OPACITY)),
        };
    }
    let search_keys = search.map(Matcher::phrase_keys).unwrap_or_default();
    let search_fills = search_phrase_fills(&search_keys, tone);
    let find_fills = find_phrase_fills(&find.phrase_keys(), &search_keys, tone);
    MatchPaints {
        search: search_paints(&search_ranges, &search_fills, false),
        find: search_paints(&find_ranges, &find_fills, false),
    }
}

/// What the virtualized list needs to build the rows on its own.
struct PaneRows {
    /// Whether the rows are laid out in the view's columns (the Parsed View).
    /// The layout and the Focus Find are read from the view when the rows
    /// are built, so a frame copies neither.
    columns: bool,
    view: gpui::Entity<AppView>,
    rows: Arc<Vec<FocusRow>>,
    source: PaneSource,
    selected: Option<usize>,
    search_matcher: Option<Matcher>,
    show_source: bool,
    colors: CanvasColors,
    selection: Option<TextSelection>,
    row_height: f32,
    font_size: f32,
}

impl PaneRows {
    fn row(
        &self,
        index: usize,
        app: &AppView,
        mono_font: &gpui::SharedString,
    ) -> Option<gpui::Stateful<gpui::Div>> {
        let entries = app.rows();
        let find = app.model.focus.focus.find();
        let row = *self.rows.get(index)?;
        let colors = self.colors;
        // Each row is read as a `LogEntry`: the Parsed View has them, a Raw
        // line gets a plain one that carries its Markers.
        let raw_entry;
        let break_label: Option<String>;
        let row_markers: &[crate::marker::TextMarker];
        let row_source: Option<&str>;
        let (entry, paint, number, source_name): (crate::rows::RowRef, Option<&RowPaint>, usize, Option<String>) =
            match (&self.source, row) {
                (PaneSource::Parsed { paints }, FocusRow::Entry(ix)) => {
                    let e = entries.get(ix)?;
                    break_label = e.break_before.as_ref().map(|m| m.label.clone());
                    row_markers = entries.markers(ix);
                    row_source = entries.source(ix);
                    let number = e.index;
                    (e, paints.get(ix), number, row_source.map(str::to_string))
                }
                (PaneSource::Raw { sections, markers }, FocusRow::Raw { section, line }) => {
                    let s = sections.get(section)?;
                    let text = s.lines.get(line)?;
                    let mut e = LogEntry::new(
                        line + 1,
                        0.0,
                        String::new(),
                        String::new(),
                        LogLevel::Unknown,
                        text.to_string(),
                        text.to_string(),
                    );
                    e.markers = markers
                        .get(&s.file_id)
                        .and_then(|m| m.get(&(line + 1)))
                        .cloned()
                        .unwrap_or_default();
                    raw_entry = e;
                    row_markers = &raw_entry.markers;
                    row_source = None;
                    break_label = s.breaks.get(&line).map(|m| m.label.clone());
                    (crate::rows::RowRef::Borrowed(&raw_entry), None, line + 1, Some(s.display_name.clone()))
                }
                _ => return None,
            };
        let parsed = matches!(self.source, PaneSource::Parsed { .. });
        let tone = colors.tone();
        let base_bg = match paint {
            Some(p) => colors
                .background
                .blend(gpui::rgb(p.color.with_weight(Weight::Row, tone)).into()),
            None => colors.background,
        };
        let is_selected = self.selected == Some(index);
        let is_find_current = find.current_row() == Some(index);
        let search_ranges = match &self.search_matcher {
            Some(m) if m.is_match(&entry.raw_line) => m.find_ranges(&entry.raw_line),
            _ => Vec::new(),
        };
        let mut paints = match_paints(&entry.raw_line, self.search_matcher.as_ref(), find, app.phrase_colors(), &colors);
        // Focus Find paints over Search, as before.
        let mut search_paints = std::mem::take(&mut paints.search);
        search_paints.append(&mut paints.find);
        let selected_in_line = self.selection.and_then(|s| s.range_in_row(index, entry.raw_line.len()));
        let columns = (self.columns && parsed).then_some(&app.model.settings.column_layout);
        let hidden_match = columns.and_then(|layout| {
            crate::ui::cells::hidden_matches_in(&entry, &search_ranges, &layout.pane_columns())
                .map(|hidden| crate::ui::cells::hidden_matches_tooltip(&hidden, layout))
        });
        // Matches are painted on whichever cell holds them, in bytes of the line.
        let text_highlights = app.text_highlights_preview().ranges(&entry.raw_line);
        let ctx = CellCtx {
            colors: &colors,
            entry: &entry,
            markers: row_markers,
            text_highlights: &text_highlights,
            value_colors: if parsed { app.model.query.value_colors.as_deref() } else { None },
            source: row_source,
            search_ranges: &[],
            find_ranges: &[],
            line_search: &[],
            search_paints: &search_paints,
            selected: selected_in_line.as_ref(),
            tone,
            source_tint: None,
        };
        let level_symbol = level_marker(entry.level).map_or(" ", |m| m.symbol());
        // The current Match outranks the selected row, as on the Log Canvas.
        let outline = if is_find_current {
            Some(colors.find)
        } else if is_selected {
            Some(colors.header_fg)
        } else {
            None
        };
        Some(
            div()
                .id(ElementId::from(("focus-row", index)))
                .h(px(self.row_height))
                .min_w_full()
                .relative()
                .flex()
                .flex_row()
                .items_center()
                // Monospace, like the Log Canvas rows: hit-testing a pointer
                // assumes every character is the same width.
                .font_family(mono_font.clone())
                .text_size(px(self.font_size))
                .bg(if is_selected { base_bg.blend(colors.selected.opacity(0.5)) } else { base_bg })
                .child({
                    // Muted, or the stderr color for a line of a command's
                    // standard error.
                    let stderr = entry.stream == Some(crate::model::Stream::Stderr);
                    div()
                        .id(ElementId::from(("focus-line-number", index)))
                        .flex_shrink_0()
                        .w(px(NUMBER_WIDTH))
                        .px_2()
                        .text_right()
                        .text_color(if stderr { colors.stderr } else { colors.muted })
                        .when(stderr, |d| {
                            d.tooltip(|window, cx| gpui_component::tooltip::Tooltip::new("stderr").build(window, cx))
                        })
                        .relative()
                        .when_some(hidden_match, |d, tip| {
                            d.child(crate::ui::canvas::hidden_match_mark(
                                ElementId::from(("focus-hidden-match", index)),
                                tip,
                                &colors,
                            ))
                        })
                        .child(crate::live::line_number_text(number))
                })
                .when(parsed, |this| {
                    this.child(
                        div()
                            .flex_shrink_0()
                            .w(px(LEVEL_WIDTH))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_xs()
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(colors.level(entry.level))
                            .child(level_symbol),
                    )
                })
                .when_some(columns, |this, layout| {
                    let mut this = this;
                    for col in layout.pane_columns() {
                        this = this.child(crate::ui::canvas::render_column_cell(col, layout, &ctx));
                    }
                    this.child(
                        div()
                            .flex_1()
                            .px_2()
                            .whitespace_nowrap()
                            .pr_16()
                            .child(render_text_cell(&ctx, TextCell::Message)),
                    )
                })
                .when(columns.is_none() && self.show_source, |this| {
                    this.child(
                        div()
                            .flex_shrink_0()
                            .w(px(SOURCE_WIDTH))
                            .px_2()
                            .text_color(colors.muted)
                            .truncate()
                            .child(source_name.unwrap_or_default()),
                    )
                })
                .when(columns.is_none(), |this| {
                    this.child(
                        div()
                            .flex_1()
                            .px_2()
                            .whitespace_nowrap()
                            .pr_16()
                            .child(render_text_cell(&ctx, TextCell::Raw)),
                    )
                })
                .when_some(outline, |row, color| {
                    row.child(
                        div().absolute().top_0().left_0().right_0().bottom_0().border_1().border_color(color),
                    )
                })
                .when_some(break_label, |row, label| {
                    use crate::ui::canvas::BreakPlace;
                    let place = if index == 0 { BreakPlace::FirstRow } else { BreakPlace::Above };
                    row.child(crate::ui::canvas::render_break(label, px(NUMBER_WIDTH + 8.0), &colors, None, place))
                }),
        )
    }
}

/// The Column Headers of the pane in the Parsed View: the view's columns
/// under their names, sliding with the pane's horizontal scroll.
fn render_column_header(
    layout: &crate::column::ColumnLayoutState,
    scroll_handle: &gpui::UniformListScrollHandle,
    colors: &CanvasColors,
) -> gpui::AnyElement {
    let scroll_x = crate::ui::canvas::horizontal_scroll_x(scroll_handle);
    let mut row = h_flex()
        .relative()
        .left(-scroll_x)
        .h_full()
        .items_center()
        .child(div().flex_shrink_0().w(px(NUMBER_WIDTH + LEVEL_WIDTH)));
    for col in layout.pane_columns() {
        row = row.child(
            div()
                .flex_shrink_0()
                .w(px(layout.width(col)))
                .when(col.is_compact(), |d| d.px_1())
                .when(!col.is_compact(), |d| d.px_2())
                .truncate()
                .child(layout.header_text(col).to_string()),
        );
    }
    let message = "MESSAGE".to_string();
    row = row.child(div().px_2().whitespace_nowrap().child(message));
    div()
        .id("focus-pane-column-header")
        .h(px(22.0))
        .w_full()
        .flex_shrink_0()
        .overflow_hidden()
        .border_b_1()
        .border_color(colors.border)
        .bg(colors.header_bg)
        .text_color(colors.header_fg)
        .text_xs()
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .child(row)
        .into_any_element()
}

/// The clock button beside the Focus Find field listing the Recent Find
/// expressions: click one to find it, × to forget it.
fn find_history_button(items: Vec<String>, view: gpui::Entity<AppView>) -> gpui::AnyElement {
    Popover::new("find-history")
        .trigger(
            Button::new("find-history-button")
                .ghost()
                .xsmall()
                .icon(IconName::Clock)
                .tooltip("Recent finds (↑ in an empty field)"),
        )
        .content(move |_, _window, cx| {
            let muted = cx.theme().muted_foreground;
            let mut list = v_flex().w(px(320.0)).gap_0p5().p_1().text_sm();
            for (ix, item) in items.iter().enumerate() {
                let (pick, remove) = (view.clone(), view.clone());
                let (picked, removed) = (item.clone(), item.clone());
                list = list.child(
                    h_flex()
                        .id(("find-history-item", ix))
                        .px_2()
                        .py_1()
                        .gap_2()
                        .items_center()
                        .rounded_md()
                        .cursor_pointer()
                        .hover(|s| s.bg(cx.theme().secondary))
                        .on_click(move |_, _window, cx| pick.update(cx, |this, cx| this.pick_find_history(&picked, cx)))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .truncate()
                                .font_family(cx.theme().mono_font_family.clone())
                                .child(item.clone()),
                        )
                        .child(
                            Button::new(("find-history-remove", ix))
                                .ghost()
                                .xsmall()
                                .icon(IconName::X)
                                .text_color(muted)
                                .tooltip("Forget this find")
                                .on_click(move |_, _, cx| {
                                    cx.stop_propagation();
                                    remove.update(cx, |this, cx| this.remove_find_history(&removed, cx))
                                }),
                        ),
                );
            }
            list
        })
        .into_any_element()
}
