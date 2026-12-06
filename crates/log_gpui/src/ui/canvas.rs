use crate::density::TextScale;
use crate::marker::level_marker;
use crate::model::{LogEntry, LogLevel};
use crate::palette::{HighlightColor, Tone, Weight, text_rgb};
use crate::search::SearchState;
use crate::text_selection::{TextSelection, clip_to_span};
use crate::ui::cells::{Layer, TextCell, cell_text, compose, shows_placeholder};
use gpui_component::ActiveTheme as _;
use gpui::AnimationExt as _;
use gpui::StyledText;
use gpui::{
    AppContext as _, ElementId, InteractiveElement, IntoElement, ListHorizontalSizingBehavior,
    MouseButton, ParentElement, Pixels, Render, StatefulInteractiveElement, Styled,
    UniformListScrollHandle, Window, div, prelude::FluentBuilder as _, px, uniform_list,
};
use gpui_component::Icon;
use gpui_kit::assets::IconName;
use gpui_component::menu::ContextMenuExt as _;
use gpui_component::scroll::ScrollableElement as _;
use std::sync::Arc;

use crate::column::{ColumnLayoutState, PinToggleState, PinnableColumn};

#[derive(Clone)]
pub struct ResizeColumn {
    pub col: PinnableColumn,
}

impl Render for ResizeColumn {
    fn render(&mut self, _window: &mut Window, _cx: &mut gpui::Context<Self>) -> impl IntoElement {
        div()
    }
}
/// Helper to extract horizontal scroll offset from UniformListScrollHandle.
#[inline]
pub fn horizontal_scroll_x(scroll_handle: &UniformListScrollHandle) -> Pixels {
    (-scroll_handle.0.borrow().base_handle.offset().x).max(px(0.0))
}

/// Theme colors the table needs, resolved by the caller.
#[derive(Clone, Copy)]
pub struct CanvasColors {
    pub background: gpui::Hsla,
    pub header_bg: gpui::Hsla,
    pub header_fg: gpui::Hsla,
    pub border: gpui::Hsla,
    pub selected: gpui::Hsla,
    pub search: gpui::Hsla,
    /// Paint of the Focus Find matches in the Focus Pane.
    pub find: gpui::Hsla,
    pub muted: gpui::Hsla,
    pub danger: gpui::Hsla,
    pub warning: gpui::Hsla,
    pub info: gpui::Hsla,
    /// Color of the line number of a stderr line (not the color of a level).
    pub stderr: gpui::Hsla,
    /// Paint of the selected text.
    pub text_selection: gpui::Hsla,
    /// Whether the dark theme is active (picks the palette's dark values).
    pub dark: bool,
    /// The colors of Syntax Color; `None` when the setting is off.
    pub syntax: Option<SyntaxPalette>,
}

/// The colors Syntax Color paints tokens in, besides the level colors.
#[derive(Clone, Copy)]
pub struct SyntaxPalette {
    pub timestamp: gpui::Hsla,
    pub stack_trace: gpui::Hsla,
    pub caused_by: gpui::Hsla,
    pub module: gpui::Hsla,
    pub number: gpui::Hsla,
    pub string: gpui::Hsla,
    pub identifier: gpui::Hsla,
    pub key: gpui::Hsla,
}

impl SyntaxPalette {
    /// Fixed per light/dark theme; every color keeps 4.5:1 against the
    /// theme's background.
    pub fn new(dark: bool) -> Self {
        let h = |deg: f32, s: f32, l: f32| gpui::hsla(deg / 360.0, s, l, 1.0);
        if dark {
            Self {
                timestamp: h(215.0, 0.22, 0.73),
                stack_trace: h(220.0, 0.10, 0.71),
                caused_by: h(350.0, 0.65, 0.76),
                module: h(265.0, 0.70, 0.77),
                number: h(25.0, 0.85, 0.68),
                string: h(165.0, 0.50, 0.65),
                identifier: h(190.0, 0.70, 0.68),
                key: h(220.0, 0.80, 0.74),
            }
        } else {
            Self {
                timestamp: h(215.0, 0.30, 0.38),
                stack_trace: h(220.0, 0.08, 0.38),
                caused_by: h(350.0, 0.60, 0.40),
                module: h(265.0, 0.50, 0.42),
                number: h(22.0, 0.85, 0.36),
                string: h(165.0, 0.80, 0.26),
                identifier: h(190.0, 0.85, 0.27),
                key: h(220.0, 0.70, 0.42),
            }
        }
    }
}

/// The single Match color: shared Match paint when Phrase colors are off, the
/// current-Match outline and the faint tint on Matching rows. Fixed, the same
/// in both themes.
pub fn search_match_color(_dark: bool) -> gpui::Hsla {
    gpui::hsla(0.55, 0.85, 0.55, 1.0)
}

/// Hues of the Source File tints, in the order files take them: none is the
/// red or yellow of a Level Marker.
const SOURCE_TINT_HUES: [f32; 8] = [0.58, 0.47, 0.75, 0.90, 0.33, 0.07, 0.52, 0.22];

/// The tint of the Source File with tint index `ix` (see
/// `LogSpace::source_tint_index`), soft enough to keep text beside it
/// readable.
pub fn source_tint(ix: usize, dark: bool) -> gpui::Hsla {
    let hue = SOURCE_TINT_HUES[ix % SOURCE_TINT_HUES.len()];
    if dark { gpui::hsla(hue, 0.55, 0.62, 1.0) } else { gpui::hsla(hue, 0.6, 0.40, 1.0) }
}

/// The color the line number of a stderr line is drawn in: a soft red that is
/// not the red of the Level Marker.
pub fn stderr_color(dark: bool) -> gpui::Hsla {
    if dark { gpui::hsla(8.0 / 360.0, 0.78, 0.72, 1.0) } else { gpui::hsla(8.0 / 360.0, 0.62, 0.46, 1.0) }
}

impl CanvasColors {
    /// The color paints of the tokens of `text`, in bytes of `text`; empty
    /// when Syntax Color is off.
    pub fn syntax_paints(
        &self,
        text: &str,
        scope: crate::syntax_color::Scope,
    ) -> Vec<(std::ops::Range<usize>, gpui::Hsla)> {
        use crate::syntax_color::TokenKind;
        let Some(palette) = &self.syntax else {
            return Vec::new();
        };
        crate::syntax_color::tokenize(text, scope)
            .into_iter()
            .map(|t| {
                let color = match t.kind {
                    TokenKind::Timestamp => palette.timestamp,
                    TokenKind::Level(level) => self.level(level),
                    TokenKind::StackTrace => palette.stack_trace,
                    TokenKind::CausedBy => palette.caused_by,
                    TokenKind::Module => palette.module,
                    TokenKind::Number => palette.number,
                    TokenKind::String => palette.string,
                    TokenKind::Identifier => palette.identifier,
                    TokenKind::Key => palette.key,
                };
                (t.range, color)
            })
            .collect()
    }

    pub fn tone(&self) -> Tone {
        if self.dark { Tone::Dark } else { Tone::Light }
    }

    pub(crate) fn level(&self, level: LogLevel) -> gpui::Hsla {
        match level {
            LogLevel::Fatal | LogLevel::Error => self.danger,
            LogLevel::Warn => self.warning,
            LogLevel::Info => self.info,
            LogLevel::Debug | LogLevel::Verbose | LogLevel::Unknown => self.muted,
        }
    }
}

pub struct CanvasViewState<'a> {
    pub view: gpui::Entity<crate::app::AppView>,
    /// Rows of the view: every row shows, row `n` at position `n`.
    pub rows: usize,
    /// Position of the row with the longest message (sets the list's width).
    pub longest_row: usize,
    pub selected_row_pos: Option<usize>,
    /// The row a jump just landed on, and the jump's count: it flashes.
    pub row_flash: Option<(usize, u64)>,
    /// The Highlight Rule paint of each entry (by entry position).
    pub paints: Arc<crate::highlight::RowPaints>,
    pub selection: Option<TextSelection>,
    /// The Marker being recolored `(row, byte, color)`: shown in the color the bar points at.
    pub marker_preview: Option<(usize, usize, HighlightColor)>,
    /// Receives where the rows are on screen while painting.
    pub bounds_sink: std::rc::Rc<std::cell::Cell<gpui::Bounds<Pixels>>>,
    pub density: TextScale,
    /// Whether the minimap shows beside the table.
    pub show_minimap: bool,
    /// Whether Matches are painted per Phrase (else one shared color).
    pub phrase_colors: bool,
    pub column_layout: &'a crate::column::ColumnLayoutState,
    pub search_state: &'a SearchState,
    pub colors: CanvasColors,
    pub scroll_handle: &'a UniformListScrollHandle,
    /// Coverage of each Field Column laid out: Parent Lines with a value,
    /// and all Parent Lines.
    pub coverage: std::collections::HashMap<crate::model::FieldKey, (usize, usize)>,
    /// Whether the Field Columns are being read again (a Detected Field turned on or off): their
    /// headers show a thin bar meanwhile.
    pub reading_fields: bool,
    /// The tint of each Source File by `file_id`; empty for one file.
    pub source_tints: Arc<std::collections::HashMap<Arc<str>, gpui::Hsla>>,
    /// The Text Highlights of the project.
    pub text_highlights: Arc<crate::text_highlight::HighlightMatcher>,
    /// Value Colors; `None` while they are off.
    pub value_colors: Option<Arc<crate::value_color::ValueColors>>,
}

pub struct LogCanvas;

/// How long the row a jump lands on stays flashed.
pub const ROW_FLASH: std::time::Duration = std::time::Duration::from_millis(900);

impl LogCanvas {
    pub fn render(state: CanvasViewState) -> gpui::AnyElement {
        let total_visible = state.rows;
        let row_height = state.density.row_height();
        let font_size = state.density.font_size();

        let gutter_width = px(state.column_layout.gutter_width());
        let scroll_x = horizontal_scroll_x(state.scroll_handle);

        let sticky_partition_width = state.column_layout.sticky_partition_width();
        let is_divider_active = ColumnLayoutState::is_partition_divider_active(f32::from(scroll_x));
        let pinned_columns = state.column_layout.pinned_columns();
        let unpinned_columns = state.column_layout.unpinned_columns();

        // 1. Column Headers (Zed Minimalist Header with Unified Sticky Partition)
        // Pinned columns anchor to the left margin in schema order
        // Unpinned columns and MESSAGE scroll horizontally underneath
        let anchored_width = px(sticky_partition_width);
        let mut anchored_header = div()
            .absolute()
            .top_0()
            .bottom_0()
            .left_0()
            .w(anchored_width)
            .flex()
            .flex_row()
            .items_center()
            .bg(state.colors.background)
            .child(div().absolute().inset_0().bg(state.colors.header_bg))
            .border_color(state.colors.border)
            .map(|d| apply_partition_divider_style(d, is_divider_active))
            .child(
                // Stationary Gutter Header
                div()
                    .flex_shrink_0()
                    .w(gutter_width)
                    .h_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .child(div().w(px(64.0)).px_2().text_right().child("#"))
                    .child(div().w(px(24.0)).text_center().child("•")),
            );

        for pinned in pinned_columns {
            let w = state.column_layout.width(*pinned);
            anchored_header =
                anchored_header.child(render_pinnable_column_header(*pinned, px(w), true, &state));
        }

        let mut scrolling_header_cols = div()
            .flex()
            .flex_row()
            .items_center()
            .relative()
            .left(-scroll_x)
            .ml(anchored_width);

        for col in &unpinned_columns {
            let w = state.column_layout.width(*col);
            scrolling_header_cols =
                scrolling_header_cols.child(render_pinnable_column_header(*col, px(w), false, &state));
        }

        scrolling_header_cols = scrolling_header_cols.child(render_message_header());

        let header = div()
            .h(px(26.0))
            .w_full()
            .relative()
            .overflow_hidden()
            .flex()
            .flex_row()
            .items_center()
            .bg(state.colors.header_bg)
            .text_color(state.colors.header_fg)
            .border_b_1()
            .border_color(state.colors.border)
            .text_xs()
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .child(
                // Base scrolling columns container
                div()
                    .flex_1()
                    .h_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .child(scrolling_header_cols),
            )
            .child(
                div()
                    // Spacer for the minimap and the scrollbar
                    .w(px(SCROLLBAR_WIDTH
                        + if state.show_minimap {
                            MINIMAP_WIDTH
                        } else {
                            0.0
                        }))
                    .child(""),
            )
            .child(anchored_header);

        // 2. Virtualized List using uniform_list
        // The view shows every entry, so an entry's position is its row.
        let longest_vis_pos = state.longest_row.min(total_visible.saturating_sub(1));
        let env = RowEnv {
            rows: total_visible,
            view: state.view.clone(),
            colors: state.colors,
            selected_pos: state.selected_row_pos,
            row_flash: state.row_flash,
            phrase_colors: state.phrase_colors,
            phrase_fills: Arc::new(
                state
                    .search_state
                    .matcher
                    .as_ref()
                    .map(|m| search_phrase_fills(&m.phrase_keys(), state.colors.tone()))
                    .unwrap_or_default(),
            ),
            search_matcher: state.search_state.matcher.clone(),
            matched_positions: state.search_state.matched_rows.clone(),
            current_match_pos: state.search_state.current_match_pos(),
            scroll_handle: state.scroll_handle.clone(),
            layout: state.column_layout.clone(),
            paints: state.paints.clone(),
            selection: state.selection,
            marker_preview: state.marker_preview.clone(),
            row_height,
            font_size,
            source_tints: state.source_tints.clone(),
            text_highlights: state.text_highlights.clone(),
            value_colors: state.value_colors.clone(),
        };

        let list = uniform_list(
            "log_canvas_list",
            total_visible,
            move |range, _window, cx| {
                // The rows are read from the view as each one is drawn, so a
                // frame never copies them.
                let mono_font = cx.theme().mono_font_family.clone();
                let rows = env.view.read(cx).rows();
                // Rows whose line is not read yet are drawn as placeholders,
                // and read on a worker thread after this frame.
                let mut missing = Vec::new();
                let drawn = range
                    .filter_map(|vis_pos| env.row(vis_pos, &rows, &mono_font, &mut missing))
                    .collect::<Vec<_>>();
                if !missing.is_empty() {
                    let view = env.view.clone();
                    cx.defer(move |cx| view.update(cx, |this, cx| this.read_rows_soon(missing, cx)));
                }
                drawn
            },
        )
        .size_full()
        .with_width_from_item(Some(longest_vis_pos))
        .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
        .track_scroll(state.scroll_handle);

        // 3. Minimap: the whole log as one thin bar per row, with the part in view shaded.
        let colors = state.colors;
        let minimap_view = state.view.clone();
        let minimap_matches = state.search_state.matched_rows.clone();
        let minimap_selected = state.selected_row_pos;
        let minimap_handle = state.scroll_handle.clone();
        let minimap_current = state.search_state.current_match_pos();
        let minimap_matcher = state.search_state.matcher.clone();
        let minimap_paints = state.paints.clone();
        let minimap_phrase_colors = state.phrase_colors;
        let minimap_fills = minimap_matcher
            .as_ref()
            .map(|m| search_phrase_fills(&m.phrase_keys(), colors.tone()))
            .unwrap_or_default();
        let minimap_canvas = gpui::canvas(
            |_, _, _| (),
            move |bounds, _, window, cx| {
                let (start, rows_fit, first_visible, visible_rows) = minimap_window(
                    &minimap_handle,
                    total_visible,
                    bounds.size.height,
                    row_height,
                );
                let entries = minimap_view.read(cx).rows();
                let bar_max = MINIMAP_WIDTH - 10.0;
                // Like the rows of the list: what is not read yet has no bar
                // for now, and is read after this frame.
                let mut missing = Vec::new();
                for r in 0..rows_fit {
                    let pos = start + r;
                    if pos >= total_visible {
                        break;
                    }
                    let entry_ix = pos;
                    let Some(entry) = entries.cached(entry_ix) else {
                        missing.push(entry_ix);
                        continue;
                    };
                    let y = bounds.origin.y + px(r as f32 * MINIMAP_ROW_PX);
                    let is_match = minimap_matches.binary_search(&pos).is_ok();
                    let is_selected = minimap_selected == Some(pos);
                    let width = (entry.payload().len() as f32 / 160.0).clamp(0.0, 1.0) * bar_max;
                    let width = width.max(3.0);
                    // Only the lines drawn here are asked which Phrases they hold.
                    let match_tick = is_match.then(|| {
                        let phrases = minimap_matcher
                            .as_ref()
                            .map(|m| m.phrases_in(&entry.raw_line))
                            .unwrap_or_default();
                        minimap_tick(
                            &phrases,
                            &minimap_fills,
                            width,
                            minimap_current == Some(pos),
                            minimap_phrase_colors,
                            colors.search,
                        )
                    });
                    if is_match || is_selected {
                        let tint = match (&match_tick, is_selected) {
                            (_, true) | (None, _) => colors.selected,
                            (Some(tick), false) => tick.tint,
                        };
                        window.paint_quad(gpui::fill(
                            gpui::Bounds::new(
                                gpui::point(bounds.origin.x, y),
                                gpui::size(bounds.size.width, px(MINIMAP_ROW_PX)),
                            ),
                            tint,
                        ));
                    }
                    let stripes = if let Some(marker) = entries.markers(entry_ix).first() {
                        vec![TickStripe {
                            offset: 0.0,
                            width,
                            color: gpui::rgb(marker.color.rgb(colors.tone())).into(),
                        }]
                    } else if let Some(tick) = match_tick {
                        tick.stripes
                    } else if let Some(paint) = minimap_paints.get(entry_ix) {
                        // The row's Highlight Rule, from its byte (task 7.1).
                        let rgb = paint.color.with_weight(Weight::Cell, colors.tone());
                        vec![TickStripe { offset: 0.0, width, color: gpui::rgb(rgb).into() }]
                    } else {
                        let color = match entry.level {
                            LogLevel::Fatal | LogLevel::Error | LogLevel::Warn => {
                                colors.level(entry.level)
                            }
                            _ => colors.muted.opacity(0.5),
                        };
                        vec![TickStripe { offset: 0.0, width, color }]
                    };
                    for stripe in stripes {
                        window.paint_quad(gpui::fill(
                            gpui::Bounds::new(
                                gpui::point(bounds.origin.x + px(4.0 + stripe.offset), y),
                                gpui::size(px(stripe.width), px(MINIMAP_ROW_PX - 1.0)),
                            ),
                            stripe.color,
                        ));
                    }
                }

                if !missing.is_empty() {
                    let view = minimap_view.clone();
                    cx.defer(move |cx| view.update(cx, |this, cx| this.read_rows_soon(missing, cx)));
                }
                let top = ((first_visible - start as f32) * MINIMAP_ROW_PX).max(0.0);
                let bottom = ((first_visible + visible_rows - start as f32) * MINIMAP_ROW_PX)
                    .min(f32::from(bounds.size.height));
                if bottom > top {
                    window.paint_quad(gpui::quad(
                        gpui::Bounds::new(
                            gpui::point(bounds.origin.x, bounds.origin.y + px(top)),
                            gpui::size(bounds.size.width, px((bottom - top).max(6.0))),
                        ),
                        px(0.0),
                        colors.muted.opacity(0.2),
                        px(1.0),
                        colors.muted.opacity(0.35),
                        gpui::BorderStyle::default(),
                    ));
                }
            },
        )
        .absolute()
        .size_full();

        // Scroll so the row under the mouse is centred in the list.
        fn scroll_to_minimap_y(
            handle: &UniformListScrollHandle,
            y: Pixels,
            total: usize,
            row_height: f32,
            window: &mut Window,
        ) {
            let base = handle.0.borrow().base_handle.clone();
            let list = base.bounds();
            if list.size.height <= px(0.0) || total == 0 {
                return;
            }
            let (start, _, _, _) = minimap_window(handle, total, list.size.height, row_height);
            let row = start as f32 + f32::from(y - list.origin.y) / MINIMAP_ROW_PX;
            let viewport = list.size.height;
            let max = base.max_offset().y.max(px(0.0));
            let top = (px(row * row_height) - viewport * 0.5).clamp(px(0.0), max);
            base.set_offset(gpui::point(base.offset().x, -top));
            window.refresh();
        }

        let (handle_down, handle_move) = (state.scroll_handle.clone(), state.scroll_handle.clone());
        let minimap_total = total_visible;
        let minimap = div()
            .id("minimap")
            .cursor_pointer()
            .flex_shrink_0()
            .w(px(MINIMAP_WIDTH))
            .h_full()
            .border_l_1()
            .relative()
            .child(minimap_canvas)
            .on_mouse_move(move |event: &gpui::MouseMoveEvent, window, _cx| {
                if event.pressed_button == Some(MouseButton::Left) {
                    scroll_to_minimap_y(
                        &handle_move,
                        event.position.y,
                        minimap_total,
                        row_height,
                        window,
                    );
                }
            })
            .on_mouse_down(
                MouseButton::Left,
                move |event: &gpui::MouseDownEvent, window, _cx| {
                    scroll_to_minimap_y(
                        &handle_down,
                        event.position.y,
                        minimap_total,
                        row_height,
                        window,
                    );
                },
            );

        // 5. Combined Canvas Container
        div()
            .flex_1()
            .h_full()
            .flex()
            .flex_col()
            .child(header)
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .flex()
                    .flex_row()
                    .relative()
                    .child({
                        let bounds_sink = state.bounds_sink.clone();
                        let alt_handle = state.scroll_handle.clone();
                        let (v_down, v_right, v_move, v_up, v_up_out) = (
                            state.view.clone(),
                            state.view.clone(),
                            state.view.clone(),
                            state.view.clone(),
                            state.view.clone(),
                        );
                        let view_menu = state.view.clone();
                        div()
                            .id("canvas_list_container")
                            .flex_1()
                            .min_w(px(0.0))
                            .h_full()
                            .overflow_hidden()
                            .relative()
                            .horizontal_scrollbar(state.scroll_handle)
                            .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                                v_down.update(cx, |this, cx| {
                                    this.start_text_selection(event.position, window, cx)
                                });
                            })
                            .on_mouse_down(MouseButton::Right, move |event, window, cx| {
                                v_right.update(cx, |this, cx| {
                                    this.on_parsed_right_click(event.position, window, cx)
                                });
                            })
                            .on_mouse_move(move |event, window, cx| {
                                if event.pressed_button == Some(MouseButton::Left) {
                                    v_move.update(cx, |this, cx| {
                                        this.drag_text_selection(event.position, window, cx)
                                    });
                                }
                            })
                            .on_mouse_up(MouseButton::Left, move |_, _window, cx| {
                                v_up.update(cx, |this, cx| {
                                    this.finish_text_selection(cx)
                                });
                            })
                            .on_mouse_up_out(MouseButton::Left, move |_, _window, cx| {
                                v_up_out.update(cx, |this, cx| {
                                    this.finish_text_selection(cx)
                                });
                            })
                            .child(
                                gpui::canvas(
                                    |bounds, _, _| bounds,
                                    move |bounds, _, window, _| {
                                        bounds_sink.set(bounds);
                                        boost_scroll_with_alt(&alt_handle, bounds, window);
                                    },
                                )
                                .absolute()
                                .size_full(),
                            )
                            .child(list)
                            .context_menu(move |menu, _window, cx| {
                                crate::ui::selection_menu::selection_menu(menu, &view_menu, cx)
                            })
                    })
                    .when(state.show_minimap, |el| el.child(minimap))
                    // The scrollbar sits at the far right, with the minimap to its left.
                    // Its own column, so it never covers the rows or the minimap.
                    .child(
                        div()
                            .w(px(SCROLLBAR_WIDTH))
                            .h_full()
                            .flex_shrink_0()
                            .relative()
                            .child(
                                div().absolute().inset_0().child(
                                    gpui_component::scroll::Scrollbar::new(state.scroll_handle)
                                        .id("canvas-vscrollbar")
                                        .axis(gpui_component::scroll::ScrollbarAxis::Vertical)
                                        .viewport_from_layout()
                                        .styles(|styles| styles.thumb(|t| t.min_length(px(120.0)))),
                                ),
                            ),
                    ),
            )
            .into_any_element()
    }
}

/// The glyph for an icon the core names.
fn icon_name(icon: log_core::column::Icon) -> IconName {
    match icon {
        log_core::column::Icon::Pin => IconName::Pin,
        log_core::column::Icon::PinOff => IconName::PinOff,
    }
}

fn render_pinnable_column_header(
    col: PinnableColumn,
    width: Pixels,
    is_sticky: bool,
    state: &CanvasViewState,
) -> impl IntoElement {
    let toggle_state = state.column_layout.pin_toggle_state(col);
    let view_header = state.view.clone();
    let view_toggle = state.view.clone();
    let view_click = state.view.clone();

    // In UnpinnedIdle state, render a non-interactive spacer so it never intercepts clicks
    let toggle_element = match toggle_state {
        PinToggleState::UnpinnedIdle => div().into_any_element(),
        state_variant => {
            if let Some(icon) = state_variant.icon() {
                let btn = div()
                    .id(ElementId::from(col.element_name(if is_sticky {
                        "sticky_pin_toggle"
                    } else {
                        "pin_toggle"
                    })))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(16.0))
                    .h(px(16.0))
                    .rounded_md()
                    .on_hover(move |is_hovered, _window, cx| {
                        view_toggle.update(cx, |this, cx| {
                            this.set_column_toggle_hovered(col, *is_hovered, cx);
                        });
                    })
                    .on_click(move |_event, _window, cx| {
                        cx.stop_propagation();
                        view_click.update(cx, |this, cx| {
                            this.toggle_pin_column(col, cx);
                        });
                    });

                btn.child(Icon::new(icon_name(icon)).size_3()).into_any_element()
            } else {
                div().w(px(16.0)).h(px(16.0)).into_any_element()
            }
        }
    };

    let mut header_div = div()
        .id(ElementId::from(col.element_name(if is_sticky {
            "sticky_header_col"
        } else {
            "header_col"
        })))
        .flex_shrink_0()
        .w(width)
        .h_full()
        .relative()
        .flex()
        .flex_row()
        .items_center()
        .overflow_hidden()
        .on_hover(move |is_hovered, _window, cx| {
            view_header.update(cx, |this, cx| {
                this.set_column_header_hovered(col, *is_hovered, cx);
            });
        });

    if col.is_compact() {
        header_div = header_div.px_1();
    } else {
        header_div = header_div.px_2();
    }

    let view_resize = state.view.clone();
    let view_drag_move = state.view.clone();
    let view_drag_end_up = state.view.clone();
    let view_drag_end_out = state.view.clone();

    let resize_handle = div()
        .id(ElementId::from(col.element_name("col_resize_handle")))
        .occlude()
        .cursor_col_resize()
        .absolute()
        .top_0()
        .bottom_0()
        .right_0()
        .w(px(6.0))
        .h_full()
        .on_drag(ResizeColumn { col }, |drag, _point, _window, cx| {
            cx.stop_propagation();
            cx.new(|_| drag.clone())
        })
        .on_drag_move(move |e: &gpui::DragMoveEvent<ResizeColumn>, _window, cx| {
            view_drag_move.update(cx, |this, cx| {
                this.update_column_resize(e.event.position.x, cx);
            });
        })
        .on_mouse_down(MouseButton::Left, move |event, _window, cx| {
            cx.stop_propagation();
            if event.click_count >= 2 {
                view_resize.update(cx, |this, cx| {
                    this.auto_fit_column(col, cx);
                });
            } else {
                view_resize.update(cx, |this, cx| {
                    this.start_resizing_column(col, event.position.x, cx);
                });
            }
        })
        .on_mouse_up(MouseButton::Left, move |_event, _window, cx| {
            view_drag_end_up.update(cx, |this, cx| {
                this.finish_resizing_column(cx);
            });
        })
        .on_mouse_up_out(MouseButton::Left, move |_event, _window, cx| {
            view_drag_end_out.update(cx, |this, cx| {
                this.finish_resizing_column(cx);
            });
        })
        .on_click(move |_event, _window, cx| {
            cx.stop_propagation();
        });

    let coverage = match col {
        PinnableColumn::Field(k) => state.coverage.get(&k).copied(),
        _ => None,
    };
    let title = header_title(state.column_layout.header_text(col).to_string());
    let coverage_el = coverage.and_then(|(covered, total)| {
        let label = crate::columns::coverage_label(covered, total)?;
        let tip = crate::columns::coverage_tooltip(covered, total);
        Some(
            div()
                .id(col.element_name("coverage"))
                .flex_shrink_0()
                .pr(px(18.0))
                .font_weight(gpui::FontWeight::NORMAL)
                .text_color(state.colors.muted)
                .child(label)
                .tooltip(move |window, cx| gpui_component::tooltip::Tooltip::new(tip.clone()).build(window, cx)),
        )
    });
    let reading = (state.reading_fields && col.is_field()).then(|| {
        div().absolute().left_0().right_0().bottom_0().h(px(2.0)).bg(state.colors.info.opacity(0.7))
    });
    header_div
        .child(title)
        .children(coverage_el)
        .children(reading)
        .child(
            // Overlaid on the right edge so the label keeps the full width
            // while the toggle is hidden.
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .right_1()
                .flex()
                .items_center()
                .child(toggle_element),
        )
        .child(resize_handle)
}

/// The text of a Column Header.
fn header_title(text: String) -> gpui::AnyElement {
    div().flex_1().min_w_0().truncate().child(text).into_any_element()
}

/// The MESSAGE Column Header: never hidden or pinned.
fn render_message_header() -> gpui::AnyElement {
    div()
        .id("header_col-message")
        .flex_1()
        .px_2()
        .flex()
        .child(header_title("MESSAGE".to_string()))
        .into_any_element()
}

/// Everything one row needs to draw itself, cloned out of the view state so
/// the virtualized list can build rows on its own.
struct RowEnv {
    phrase_colors: bool,
    /// Paint of each Phrase of the Search Expression.
    phrase_fills: Arc<Vec<PhraseFill>>,
    rows: usize,
    view: gpui::Entity<crate::app::AppView>,
    colors: CanvasColors,
    selected_pos: Option<usize>,
    row_flash: Option<(usize, u64)>,
    search_matcher: Option<crate::search_expr::Matcher>,
    matched_positions: Arc<Vec<usize>>,
    current_match_pos: Option<usize>,
    scroll_handle: UniformListScrollHandle,
    layout: ColumnLayoutState,
    paints: Arc<crate::highlight::RowPaints>,
    selection: Option<TextSelection>,
    marker_preview: Option<(usize, usize, HighlightColor)>,
    row_height: f32,
    font_size: f32,
    source_tints: Arc<std::collections::HashMap<Arc<str>, gpui::Hsla>>,
    text_highlights: Arc<crate::text_highlight::HighlightMatcher>,
    value_colors: Option<Arc<crate::value_color::ValueColors>>,
}

impl RowEnv {
    /// Color to paint a rule color with, as an opaque color over `base`.
    fn rule_color(&self, color: &HighlightColor, weight: Weight) -> gpui::Hsla {
        let rgb = color.with_weight(weight, self.colors.tone());
        gpui::rgb(rgb).into()
    }

    /// A row whose line is not read yet: as tall as a row, with nothing
    /// in it but a mark.
    fn placeholder(&self, vis_pos: usize) -> gpui::Stateful<gpui::Div> {
        div()
            .id(ElementId::from(vis_pos))
            .debug_selector(|| "row-placeholder".into())
            .h(px(self.row_height))
            .w_full()
            .flex()
            .items_center()
            .pl(px(8.0))
            .text_color(self.colors.muted)
            .child("…")
    }

    /// The element of the row at `vis_pos`; a placeholder while its line is
    /// not read yet, its row then put in `missing`.
    fn row(
        &self,
        vis_pos: usize,
        entries: &dyn crate::rows::Rows,
        mono_font: &gpui::SharedString,
        missing: &mut Vec<usize>,
    ) -> Option<gpui::Stateful<gpui::Div>> {
        let colors = self.colors;
        if vis_pos >= self.rows {
            return None;
        }
        let entry_ix = vis_pos;
        let Some(entry) = entries.cached(entry_ix) else {
            if entry_ix >= entries.len() {
                return None;
            }
            missing.push(entry_ix);
            return Some(self.placeholder(vis_pos));
        };
        let file_id = entries.file_id(entry_ix);
        let paint = self.paints.get(entry_ix);

        let level_symbol = if entry.is_continuation() {
            " "
        } else {
            level_marker(entry.level).map_or(" ", |m| m.symbol())
        };

        // Row paint, bottom to top: page → Highlight Rule → selected row →
        // Match of Search. Markers and the text selection paint on the text.
        let base_bg = match paint {
            Some(p) => colors
                .background
                .blend(self.rule_color(&p.color, Weight::Row)),
            None => colors.background,
        };
        let is_match = self.matched_positions.binary_search(&vis_pos).is_ok();
        let is_current_match = is_match && self.current_match_pos == Some(vis_pos);
        let is_selected = self.selected_pos == Some(vis_pos);
        // The selected row and the current Match are marked by an outline
        // drawn over the row (no layout shift), not by a background.
        let row_bg = if is_match && !is_current_match {
            base_bg.blend(colors.search.opacity(0.12))
        } else {
            base_bg
        };
        let outline = if is_current_match {
            Some(colors.search)
        } else if is_selected {
            Some(colors.header_fg)
        } else {
            None
        };
        // Search matches the whole line; each shown cell paints the Matches
        // it holds, and a line whose Matches are all out of sight says so.
        let phrase_ranges = match (&self.search_matcher, is_match) {
            (Some(m), true) => m.find_phrase_ranges(&entry.raw_line),
            _ => Vec::new(),
        };
        let search_ranges: Vec<(usize, usize)> = phrase_ranges.iter().map(|r| (r.start, r.end)).collect();
        let search_paints = if self.phrase_colors {
            search_paints(&phrase_ranges, &self.phrase_fills, is_current_match)
        } else {
            shared_search_paints(&phrase_ranges, colors.search)
        };
        let hidden_match = crate::ui::cells::hidden_matches(&entry, &search_ranges, &self.layout)
            .map(|hidden| crate::ui::cells::hidden_matches_tooltip(&hidden, &self.layout));
        let selected_in_line = self
            .selection
            .and_then(|s| s.range_in_row(vis_pos, entry.raw_line.len()));

        let anchored_width = px(self.layout.sticky_partition_width());
        let scroll_x = horizontal_scroll_x(&self.scroll_handle);
        let source_tint = file_id.and_then(|id| self.source_tints.get(id)).copied();
        let text_highlights = self.text_highlights.ranges(&entry.raw_line);
        let previewed_markers: Vec<crate::marker::TextMarker>;
        let markers = match &self.marker_preview {
            Some((row, byte, color)) if *row == vis_pos => {
                previewed_markers = entries
                    .markers(entry_ix)
                    .iter()
                    .map(|m| {
                        let hit = m.range.start <= *byte && *byte < m.range.end;
                        crate::marker::TextMarker { range: m.range.clone(), color: if hit { color.clone() } else { m.color.clone() } }
                    })
                    .collect();
                &previewed_markers[..]
            }
            _ => entries.markers(entry_ix),
        };
        let cell_ctx = CellCtx {
            colors: &colors,
            entry: &entry,
            markers,
            text_highlights: &text_highlights,
            value_colors: self.value_colors.as_deref(),
            source: entries.source(entry_ix),
            search_ranges: &[],
            find_ranges: &[],
            line_search: &[],
            search_paints: &search_paints,
            selected: selected_in_line.as_ref(),
            tone: colors.tone(),
            source_tint,
        };

        let view_for_row = self.view.clone();
        let view_for_gutter = self.view.clone();
        let row_element = div()
            .id(ElementId::from(vis_pos))
            .cursor_pointer()
            .h(px(self.row_height))
            .min_w_full()
            .relative()
            .flex()
            .flex_row()
            .items_center()
            .font_family(mono_font.clone())
            .text_size(px(self.font_size))
            .bg(row_bg)
            .on_click(move |_event, _window, cx| {
                view_for_row.update(cx, |this, cx| this.select_view_row(vis_pos, cx));
            })
            // 1. Horizontally scrolling data columns, shifted by the anchored
            // width so they start next to the Gutter at scroll_x = 0.
            .child({
                let mut scrolling_cols = div().flex().flex_row().items_center().ml(anchored_width);
                for col in &self.layout.unpinned_columns() {
                    scrolling_cols =
                        scrolling_cols.child(render_column_cell(*col, &self.layout, &cell_ctx));
                }
                scrolling_cols
                    .child(
                        div()
                            .flex_1()
                            .px_2()
                            .whitespace_nowrap()
                            .child(render_text_cell(&cell_ctx, TextCell::Message)),
                    )
                    // Breathing space at the right end of unconstrained rows
                    .pr_16()
            })
            // 2. Anchored partition (Gutter + pinned columns), stationary at
            // x = 0. Its opaque background lets the scrolling columns pass
            // underneath.
            .child({
                let is_divider_active = ColumnLayoutState::is_partition_divider_active(f32::from(scroll_x));
                let total_cover_width = scroll_x + anchored_width;
                div()
                    .id(ElementId::from(("anchored_partition", vis_pos)))
                    .cursor_pointer()
                    .bg(row_bg)
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left_0()
                    .w(total_cover_width)
                    .flex()
                    .flex_row()
                    .items_center()
                    .on_click(move |_event, _window, cx| {
                        view_for_gutter.update(cx, |this, cx| this.select_view_row(vis_pos, cx));
                    })
                    .child({
                        let mut inner = div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .h_full()
                            .ml(scroll_x)
                            .w(anchored_width)
                            .border_l_2()
                            .map(|d| apply_partition_divider_style(d, is_divider_active))
                            // Gutter: Line Number, in the stderr color for a line
                            // that came out of a command's standard error.
                            .child({
                                let stderr = entry.stream == Some(crate::model::Stream::Stderr);
                                div()
                                    .id(ElementId::from(("line-number", vis_pos)))
                                    .flex_shrink_0()
                                    .w(px(64.0))
                                    .px_2()
                                    .text_right()
                                    .when(stderr, |d| {
                                        d.text_color(colors.stderr).tooltip(|window, cx| {
                                            gpui_component::tooltip::Tooltip::new("stderr").build(window, cx)
                                        })
                                    })
                                    .relative()
                                    // Which Source File the line is of, beside its number.
                                    .when_some(source_tint, |d, tint| {
                                        d.child(div().absolute().left_0().top_1().bottom_1().w(px(3.0)).rounded_sm().bg(tint))
                                    })
                                    .when_some(hidden_match.clone(), |d, tip| {
                                        d.child(hidden_match_mark(ElementId::from(("hidden-match", vis_pos)), tip, &colors))
                                    })
                                    .child(crate::live::line_number_text(entry.index))
                            })
                            // Gutter: Level Marker
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .w(px(24.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(colors.level(entry.level))
                                    .child(level_symbol),
                            );
                        for pinned in self.layout.pinned_columns() {
                            inner =
                                inner.child(render_column_cell(*pinned, &self.layout, &cell_ctx));
                        }
                        inner
                    })
            });
        let break_label = entry.break_before.as_ref().map(|mark| mark.label.clone());
        let break_actions = entry.break_before.as_ref().and_then(|mark| {
            let file_id = file_id?.to_string();
            // A Remote Command's lines carry their stream: its output cannot be
            // read again, so its Breaks have no buttons.
            (break_has_actions(mark.kind) && entry.stream.is_none()).then(|| BreakActions {
                view: self.view.clone(),
                file_id,
                id: vis_pos,
            })
        });
        let label_left = scroll_x + anchored_width + px(8.0);
        let break_after = entry.break_after.as_ref().map(|mark| mark.label.clone());
        let flash = self.row_flash.filter(|&(pos, _)| pos == vis_pos).map(|(_, n)| {
            let color = outline.unwrap_or(colors.header_fg);
            div()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .bottom_0()
                .with_animation(
                    ElementId::from(("row-flash", n as usize)),
                    gpui::Animation::new(ROW_FLASH).with_easing(gpui::ease_in_out),
                    move |d, t| d.bg(color.opacity(0.35 * (1.0 - t))),
                )
        });
        Some(
            row_element
                .when_some(outline, |row, color| {
                    row.child(
                        div()
                            .absolute()
                            .top_0()
                            .left_0()
                            .right_0()
                            .bottom_0()
                            .border_1()
                            .border_color(color),
                    )
                })
                .when_some(flash, |row, flash| row.child(flash))
                .when_some(break_label, |row, label| {
                    let place = if vis_pos == 0 { BreakPlace::FirstRow } else { BreakPlace::Above };
                    row.child(render_break(label, label_left, &colors, break_actions, place))
                })
                .when_some(break_after, |row, label| {
                    row.child(render_break(label, label_left, &colors, None, BreakPlace::Below))
                }),
        )
    }
}

/// The mark in the Gutter of a Match line whose Matches are all in hidden
/// columns (or text no column shows), with a tooltip naming them.
pub(crate) fn hidden_match_mark(id: ElementId, tip: String, colors: &CanvasColors) -> gpui::AnyElement {
    div()
        .id(id)
        .absolute()
        .left(px(4.0))
        .top_0()
        .bottom_0()
        .flex()
        .items_center()
        .text_color(colors.search)
        .child(Icon::new(gpui_kit::assets::IconName::EyeOff).size_3())
        .tooltip(move |window, cx| gpui_component::tooltip::Tooltip::new(tip.clone()).build(window, cx))
        .into_any_element()
}

/// What a Break of a Remote File lets the user do about the lines above it.
pub(crate) struct BreakActions {
    pub view: gpui::Entity<crate::app::AppView>,
    pub file_id: String,
    /// Tells the buttons of two Breaks apart.
    pub id: usize,
}

/// Whether a Break of this kind sits where lines above are still on the
/// Server.
fn break_has_actions(kind: crate::live::BreakKind) -> bool {
    use crate::live::BreakKind;
    matches!(
        kind,
        BreakKind::LeftWindow
            | BreakKind::Cleared
            | BreakKind::EarlierAvailable
            | BreakKind::StartTimeOverflow
    )
}

/// A small text button on a Break.
fn break_button(
    id: ElementId,
    label: &'static str,
    colors: &CanvasColors,
    on_click: impl Fn(&mut gpui::App) + 'static,
) -> gpui::AnyElement {
    div()
        .id(id)
        .cursor_pointer()
        .px_1()
        .rounded_sm()
        .border_1()
        .border_color(colors.warning.opacity(0.7))
        .hover(|s| s.bg(colors.warning.opacity(0.2)))
        .child(label)
        .on_click(move |_event, _window, cx| {
            cx.stop_propagation();
            on_click(cx);
        })
        .into_any_element()
}

/// Where a Break is drawn on its row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BreakPlace {
    /// On the line between this row and the one above.
    Above,
    /// On the line between this row and the one below.
    Below,
    /// Inside the first row, at its top: there is no line above it, and half
    /// of the Break would be under the column header.
    FirstRow,
}

/// A Break drawn on the line between two rows: a rule with a label. It is
/// not a row, so it takes no height of its own and sits half over the row
/// above.
pub(crate) fn render_break(
    label: String,
    label_left: Pixels,
    colors: &CanvasColors,
    actions: Option<BreakActions>,
    place: BreakPlace,
) -> gpui::AnyElement {
    let buttons: Vec<gpui::AnyElement> = actions
        .map(|a| {
            // Lines the Live Window does not hold: Open in full reads them.
            let (view, file) = (a.view.clone(), a.file_id.clone());
            vec![break_button(
                ElementId::from(gpui::SharedString::from(format!("break-full-{}-{}", a.file_id, a.id))),
                "Open in full…",
                colors,
                move |cx| {
                    let id = file.clone();
                    view.update(cx, |this, cx| this.request_open_in_full(&id, cx));
                },
            )]
        })
        .unwrap_or_default();
    div()
        .absolute()
        .map(|d| match place {
            BreakPlace::Above => d.top(px(-7.0)),
            BreakPlace::Below => d.bottom(px(-7.0)),
            BreakPlace::FirstRow => d.top_0(),
        })
        .left_0()
        .right_0()
        .h(px(14.0))
        .child(
            div()
                .absolute()
                .top(px(6.5))
                .left_0()
                .right_0()
                .h(px(1.0))
                .bg(colors.warning.opacity(0.7)),
        )
        .child(
            div()
                .absolute()
                .top_0()
                .left(label_left)
                .h(px(14.0))
                .px_2()
                .flex()
                .items_center()
                .rounded_sm()
                .border_1()
                .border_color(colors.warning.opacity(0.7))
                .bg(colors.header_bg)
                .text_color(colors.warning)
                .text_size(px(10.0))
                .whitespace_nowrap()
                .gap_2()
                .child(label)
                .children(buttons),
        )
        .into_any_element()
}

/// The paint of one Phrase of the Search Expression: behind an ordinary
/// Match, and behind the Current Match (the same color, stronger).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PhraseFill {
    pub normal: gpui::Hsla,
    pub current: gpui::Hsla,
}

/// One Match range of a line, painted in its Phrase's color.
#[derive(Debug, Clone, Copy)]
pub struct SearchPaint {
    pub start: usize,
    pub end: usize,
    pub fill: gpui::Hsla,
}

fn phrase_fills_of_hues(keys: &[&str], hues: Vec<f32>, tone: Tone) -> Vec<PhraseFill> {
    hues.into_iter()
        .zip(keys)
        .map(|(hue, key)| {
            // A color the user picked is painted as it is, and stronger.
            if let Some(rgb) = crate::search_color::rgb_override(key) {
                let color = hsla_of(rgb);
                return PhraseFill {
                    normal: color.opacity(crate::search_color::CUSTOM_MATCH_OPACITY),
                    current: color.opacity(crate::search_color::CUSTOM_CURRENT_MATCH_OPACITY),
                };
            }
            let color = hsla_of(crate::search_color::phrase_rgb(hue, tone));
            PhraseFill {
                normal: color.opacity(crate::search_color::MATCH_OPACITY),
                current: color.opacity(crate::search_color::CURRENT_MATCH_OPACITY),
            }
        })
        .collect()
}

/// The paint of every distinct Phrase, from the `Matcher::phrase_keys` of a
/// Search Expression, for the given theme. Hues are generated (see
/// `search_color`).
pub fn search_phrase_fills(keys: &[&str], tone: Tone) -> Vec<PhraseFill> {
    phrase_fills_of_hues(keys, crate::search_color::phrase_hues(keys), tone)
}

/// The paint of every distinct Phrase of a Focus Find expression. A Phrase
/// that is also in the Search Expression (`search_keys`) has the color it has
/// there, so one Phrase is one color on every surface.
pub fn find_phrase_fills(keys: &[&str], search_keys: &[&str], tone: Tone) -> Vec<PhraseFill> {
    phrase_fills_of_hues(keys, crate::search_color::phrase_hues_following(keys, search_keys), tone)
}

/// The Match ranges of a line (`Matcher::find_phrase_ranges`) with the paint
/// of their Phrases; `current` picks the stronger paint of the Current Match.
pub fn search_paints(
    ranges: &[crate::search_expr::PhraseRange],
    fills: &[PhraseFill],
    current: bool,
) -> Vec<SearchPaint> {
    ranges
        .iter()
        .filter_map(|r| {
            let fill = fills.get(r.phrase)?;
            Some(SearchPaint { start: r.start, end: r.end, fill: if current { fill.current } else { fill.normal } })
        })
        .collect()
}

/// The ranges of a line all in one `fill`.
pub fn flat_paints(ranges: &[crate::search_expr::PhraseRange], fill: gpui::Hsla) -> Vec<SearchPaint> {
    ranges.iter().map(|r| SearchPaint { start: r.start, end: r.end, fill }).collect()
}

/// The Match ranges of a line, all in the one shared Match color (the
/// look with Phrase colors off).
pub fn shared_search_paints(ranges: &[crate::search_expr::PhraseRange], color: gpui::Hsla) -> Vec<SearchPaint> {
    flat_paints(ranges, color.opacity(crate::search_color::SHARED_SEARCH_OPACITY))
}

/// Narrowest a stripe of a minimap tick may be, in pixels.
pub const MIN_STRIPE_PX: f32 = 2.0;

/// One vertical stripe of a minimap tick: `offset` and `width` in pixels from
/// the tick's left edge.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TickStripe {
    pub offset: f32,
    pub width: f32,
    pub color: gpui::Hsla,
}

/// How the minimap draws a Matching line: the tint behind its row and the
/// stripes of its tick.
#[derive(Debug, Clone, PartialEq)]
pub struct MinimapTick {
    pub tint: gpui::Hsla,
    pub stripes: Vec<TickStripe>,
}

/// The tick of a Matching line on the minimap. `phrases` are the distinct
/// Phrases that occur on the line (`Matcher::phrases_in`), in expression
/// order, even those a longer Phrase covers. One Phrase: its color. Several:
/// one stripe each, or the first Phrase's color when the tick is too narrow
/// for them. `current` (the Current Match) draws stronger. With
/// `phrase_colors` off, or no Phrase known, the single `shared` color is used.
pub fn minimap_tick(
    phrases: &[usize],
    fills: &[PhraseFill],
    width: f32,
    current: bool,
    phrase_colors: bool,
    shared: gpui::Hsla,
) -> MinimapTick {
    use crate::search_color::*;
    let tint_opacity = if current { MINIMAP_CURRENT_TINT_OPACITY } else { MINIMAP_TINT_OPACITY };
    let tick_opacity = if current { MINIMAP_CURRENT_TICK_OPACITY } else { MINIMAP_TICK_OPACITY };
    let colors: Vec<gpui::Hsla> = if phrase_colors {
        phrases
            .iter()
            .filter_map(|&p| fills.get(p))
            .map(|f| gpui::Hsla { a: tick_opacity, ..f.normal })
            .collect()
    } else {
        Vec::new()
    };
    let Some(&first) = colors.first() else {
        return MinimapTick {
            tint: shared.opacity(tint_opacity),
            stripes: vec![TickStripe { offset: 0.0, width, color: shared }],
        };
    };
    let tint = gpui::Hsla { a: tint_opacity, ..first };
    let n = colors.len();
    let stripes = if n > 1 && width / n as f32 >= MIN_STRIPE_PX {
        let each = width / n as f32;
        colors
            .into_iter()
            .enumerate()
            .map(|(i, color)| TickStripe { offset: i as f32 * each, width: each, color })
            .collect()
    } else {
        vec![TickStripe { offset: 0.0, width, color: first }]
    };
    MinimapTick { tint, stripes }
}

/// The paints of the Matches of one line outside the Canvas (the Raw view).
/// A line that fails the whole expression has none. `phrase_fills` colors each
/// Match by its Phrase; `None` (Phrase colors off) paints them all in
/// `shared`.
pub fn line_match_paints(
    matcher: &crate::search_expr::Matcher,
    line: &str,
    current: bool,
    phrase_fills: Option<&[PhraseFill]>,
    shared: PhraseFill,
) -> Vec<SearchPaint> {
    if !matcher.is_match(line) {
        return Vec::new();
    }
    let ranges = matcher.find_phrase_ranges(line);
    match phrase_fills {
        Some(fills) => search_paints(&ranges, fills, current),
        None => {
            let fill = if current { shared.current } else { shared.normal };
            flat_paints(&ranges, fill)
        }
    }
}

/// What a cell needs to know about its row.
pub(crate) struct CellCtx<'a> {
    pub colors: &'a CanvasColors,
    pub entry: &'a LogEntry,
    /// The Markers painted on the line.
    pub markers: &'a [crate::marker::TextMarker],
    /// The Text Highlights painted on the line, in bytes of the stored line.
    pub text_highlights: &'a [crate::text_highlight::HighlightRange],
    /// Value Colors of the identifier cells; `None` while they are off.
    pub value_colors: Option<&'a crate::value_color::ValueColors>,
    /// The name of the line's Source File, in a Log Space.
    pub source: Option<&'a str>,
    /// Matches of Search in the message text.
    pub search_ranges: &'a [(usize, usize)],
    /// Matches of Focus Find (painted in the Focus Pane only), in bytes of
    /// the stored line.
    pub find_ranges: &'a [(usize, usize)],
    /// Matches of Search in bytes of the stored line (the Focus Pane, which
    /// finds them in the whole line), painted on whichever cell holds them.
    pub line_search: &'a [(usize, usize)],
    /// Matches of Search in bytes of the stored line, each in the color of its
    /// Phrase (see `search_paints`). Painted like `line_search`.
    pub search_paints: &'a [SearchPaint],
    /// The selected part of the line, in bytes of the stored line.
    pub selected: Option<&'a std::ops::Range<usize>>,
    pub tone: Tone,
    /// The tint of the line's Source File, in a Log Space of several files.
    pub source_tint: Option<gpui::Hsla>,
}

fn hsla_of(rgb: u32) -> gpui::Hsla {
    gpui::rgb(rgb).into()
}

/// The text of one cell, with its Value Color or Syntax Color, Text
/// Highlights, Search Matches, Markers and the text selection painted on it,
/// bottom to top. A
/// Continuation Line's other cells show a dim `_`.
pub(crate) fn render_text_cell(ctx: &CellCtx, cell: TextCell) -> gpui::AnyElement {
    if shows_placeholder(ctx.entry, cell) {
        return div()
            .text_color(ctx.colors.muted.opacity(0.5))
            .child("_")
            .into_any_element();
    }
    let Some((text, span)) = cell_text(ctx.entry, cell) else {
        return div().into_any_element();
    };
    let mut layers: Vec<Layer> = Vec::new();
    // The Value Color only colors text; any paint above with a background
    // brings its own text color.
    let value_field = match cell {
        TextCell::Module => Some(None),
        TextCell::Field(key) => Some(Some(key)),
        _ => None,
    };
    if let (Some(colors), Some(field)) = (ctx.value_colors, value_field)
        && let Some(rgb) = colors.rgb(field, text)
    {
        layers.push(Layer { range: 0..text.len(), background: None, color: Some(hsla_of(rgb)) });
    }
    // Syntax Color (message and whole lines) and Value Color (identifier
    // cells) color text of different cells: both sit lowest.
    if matches!(cell, TextCell::Message | TextCell::Raw) {
        let scope = if cell == TextCell::Raw {
            crate::syntax_color::Scope::Line
        } else {
            crate::syntax_color::Scope::Message { continuation: ctx.entry.is_continuation() }
        };
        for (range, color) in ctx.colors.syntax_paints(text, scope) {
            layers.push(Layer { range, background: None, color: Some(color) });
        }
    }
    if let Some(span) = &span {
        for h in ctx.text_highlights {
            if let Some(part) = clip_to_span(&h.range, span) {
                layers.push(Layer {
                    range: part.start - span.start..part.end - span.start,
                    background: Some(hsla_of(h.color.rgb(ctx.tone))),
                    color: Some(hsla_of(text_rgb(h.color.text_tone(ctx.tone)))),
                });
            }
        }
    }
    if matches!(cell, TextCell::Message | TextCell::Raw) {
        for &(s, e) in ctx.search_ranges {
            layers.push(Layer {
                range: s..e,
                background: Some(ctx.colors.search.opacity(0.55)),
                color: None,
            });
        }
    }
    if let Some(span) = &span {
        // Ranges of the stored line, cut to the part this cell shows.
        let line_layers = [(ctx.line_search, ctx.colors.search.opacity(0.55)), (ctx.find_ranges, ctx.colors.find.opacity(0.6))];
        for (ranges, paint) in line_layers {
            for &(s, e) in ranges {
                if let Some(part) = clip_to_span(&(s..e), span) {
                    layers.push(Layer {
                        range: part.start - span.start..part.end - span.start,
                        background: Some(paint),
                        color: None,
                    });
                }
            }
        }
        for paint in ctx.search_paints {
            if let Some(part) = clip_to_span(&(paint.start..paint.end), span) {
                layers.push(Layer {
                    range: part.start - span.start..part.end - span.start,
                    background: Some(paint.fill),
                    color: None,
                });
            }
        }
        for marker in ctx.markers {
            if let Some(part) = clip_to_span(&marker.range, span) {
                let rgb = marker.color.rgb(ctx.tone);
                layers.push(Layer {
                    range: part.start - span.start..part.end - span.start,
                    background: Some(hsla_of(rgb)),
                    color: Some(hsla_of(text_rgb(marker.color.text_tone(ctx.tone)))),
                });
            }
        }
        if let Some(sel) = ctx.selected {
            if let Some(part) = clip_to_span(sel, span) {
                layers.push(Layer {
                    range: part.start - span.start..part.end - span.start,
                    background: Some(ctx.colors.text_selection),
                    color: None,
                });
            }
        }
    }
    let highlights = compose(text, &layers);
    let el = div();
    if highlights.is_empty() {
        el.child(text.to_string()).into_any_element()
    } else {
        el.child(StyledText::new(text.to_string()).with_highlights(highlights))
            .into_any_element()
    }
}

fn render_timestamp_cell(ctx: &CellCtx, width: Pixels) -> impl IntoElement {
    div()
        .flex_shrink_0()
        .w(width)
        .px_2()
        .text_color(ctx.colors.muted)
        .truncate()
        .child(render_text_cell(ctx, TextCell::Timestamp))
}

fn render_level_cell(ctx: &CellCtx, width: Pixels) -> impl IntoElement {
    div()
        .flex_shrink_0()
        .w(width)
        .px_1()
        .text_color(ctx.colors.level(ctx.entry.level))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .truncate()
        .child(render_text_cell(ctx, TextCell::Level))
}

fn render_module_cell(ctx: &CellCtx, width: Pixels) -> impl IntoElement {
    div()
        .w(width)
        .flex_shrink_0()
        .px_2()
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .truncate()
        .child(render_text_cell(ctx, TextCell::Module))
}

/// A Field Column cell: the field's text in the line, empty when the line
/// has no value, a dim `_` on a Continuation Line.
fn render_field_cell(ctx: &CellCtx, key: crate::model::FieldKey, width: Pixels) -> impl IntoElement {
    div()
        .flex_shrink_0()
        .w(width)
        .px_2()
        .truncate()
        .child(render_text_cell(ctx, TextCell::Field(key)))
}

fn render_source_cell(ctx: &CellCtx, width: Pixels) -> impl IntoElement {
    let source = ctx.source.unwrap_or("");
    let cell = div()
        .flex_shrink_0()
        .w(width)
        .px_2()
        .text_color(ctx.source_tint.unwrap_or(ctx.colors.muted))
        .truncate();
    cell.child(source.to_string())
}

/// The Log Name of the row's Source File.
fn render_log_name_cell(ctx: &CellCtx, width: Pixels) -> impl IntoElement {
    let name = ctx.source.map_or("", crate::rotation_name::log_name);
    let cell = div().flex_shrink_0().w(width).px_2().text_color(ctx.colors.muted).truncate();
    cell.child(name.to_string())
}

fn render_stream_cell(ctx: &CellCtx, width: Pixels) -> impl IntoElement {
    let text = ctx.entry.stream.map_or("", |s| s.as_str());
    let cell = div().flex_shrink_0().w(width).px_2().text_color(ctx.colors.muted).truncate();
    cell.child(text.to_string())
}

fn apply_partition_divider_style<T: gpui::Styled>(element: T, is_active: bool) -> T {
    if is_active {
        element.border_r_1().shadow_sm()
    } else {
        element.shadow_none()
    }
}

pub(crate) fn render_column_cell(
    col: PinnableColumn,
    layout: &ColumnLayoutState,
    ctx: &CellCtx,
) -> impl IntoElement {
    let width = px(layout.width(col));
    match col {
        PinnableColumn::Timestamp => render_timestamp_cell(ctx, width).into_any_element(),
        PinnableColumn::Level => render_level_cell(ctx, width).into_any_element(),
        PinnableColumn::Module => render_module_cell(ctx, width).into_any_element(),
        PinnableColumn::Source => render_source_cell(ctx, width).into_any_element(),
        PinnableColumn::LogName => render_log_name_cell(ctx, width).into_any_element(),
        PinnableColumn::Stream => render_stream_cell(ctx, width).into_any_element(),
        PinnableColumn::Field(key) => render_field_cell(ctx, key, width).into_any_element(),
    }
}

/// How many times faster the wheel scrolls while Alt is held.
const ALT_SCROLL_FACTOR: f32 = 5.0;

/// While Alt is held, make wheel scrolling over `bounds` faster.
///
/// Runs in the capture phase, before the list scrolls by the plain wheel delta, and adds
/// the rest of the boost, so the list ends up moving `ALT_SCROLL_FACTOR` times as far.
/// Call it from the paint step of an element covering the list.
pub fn boost_scroll_with_alt(
    handle: &UniformListScrollHandle,
    bounds: gpui::Bounds<Pixels>,
    window: &mut Window,
) {
    let handle = handle.clone();
    let line_height = window.line_height();
    window.on_mouse_event(move |event: &gpui::ScrollWheelEvent, phase, window, _cx| {
        if phase != gpui::DispatchPhase::Capture
            || !event.modifiers.alt
            || !bounds.contains(&event.position)
        {
            return;
        }
        let base = handle.0.borrow().base_handle.clone();
        let extra = event.delta.pixel_delta(line_height) * (ALT_SCROLL_FACTOR - 1.0);
        let max = base.max_offset();
        let offset = base.offset();
        base.set_offset(gpui::point(
            (offset.x + extra.x).clamp(-max.x.max(px(0.0)), px(0.0)),
            (offset.y + extra.y).clamp(-max.y.max(px(0.0)), px(0.0)),
        ));
        window.refresh();
    });
}

/// Width of the column the vertical scrollbar sits in, at the far right.
const SCROLLBAR_WIDTH: f32 = 12.0;
/// Width of the minimap, left of the scrollbar.
const MINIMAP_WIDTH: f32 = 56.0;
/// Height of one row in the minimap.
const MINIMAP_ROW_PX: f32 = 3.0;

/// Which rows the minimap shows and where the list's viewport sits among them.
///
/// A log that fits is shown whole; a longer one slides along with the scroll position,
/// as in a text editor. Returns the first row shown, how many fit, the first row in view
/// and how many rows are in view.
fn minimap_window(
    handle: &UniformListScrollHandle,
    total: usize,
    height: Pixels,
    row_height: f32,
) -> (usize, usize, f32, f32) {
    let base = handle.0.borrow().base_handle.clone();
    let viewport = base.bounds().size.height;
    let max = base.max_offset().y.max(px(0.0));
    let top = (-base.offset().y).max(px(0.0)).min(max);
    let ratio = if max > px(0.0) { top / max } else { 0.0 };
    let rows_fit = (f32::from(height) / MINIMAP_ROW_PX) as usize;
    let start = if total > rows_fit {
        ((total - rows_fit) as f32 * ratio) as usize
    } else {
        0
    };
    let row_height = row_height.max(1.0);
    (
        start,
        rows_fit,
        f32::from(top) / row_height,
        f32::from(viewport) / row_height,
    )
}
