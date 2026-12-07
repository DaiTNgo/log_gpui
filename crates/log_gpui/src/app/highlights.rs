//! Logic: Highlight Rules of the active Project. A rule paints every row
//! whose value in one column meets its condition; the paint of each row is
//! worked out again whenever the rules or the rows change. The paints, the
//! paint Scan and the "+ Add rule" form are
//! `log_core::ui_model::query::highlight`; the commands here also touch the
//! Project, the session and the GPUI executor.

use super::AppView;
use crate::highlight::{HighlightRule, MESSAGE_COLUMN, RuleError, move_rule, next_rule_id};
use crate::palette::{HighlightColor, next_rule_color};
use gpui::Context;
use log_core::ui_model::query::highlight::PaintFound;

pub use log_core::ui_model::query::highlight::RuleForm;

impl AppView {
    pub fn highlight_rules(&self) -> &[HighlightRule] {
        self.active_project().map_or(&[], |p| p.highlight_rules.as_slice())
    }

    /// Work out the paint of every row of the open view. Only the Parsed View
    /// shows it.
    ///
    /// A rule that needs the text of the rows' values (a Custom Value on
    /// `message`, a column with too many values) paints at once the rows
    /// held in memory and those around the top row; the rows of files read
    /// from disk are painted by a Scan (`start_paint_scan`).
    pub fn recompute_highlight_paints(&mut self) {
        let rules = self.highlight_rules().to_vec();
        let top = self.top_row_anchor().map_or(0, |a| a.row);
        let m = &mut self.model;
        m.query.recompute_highlight_paints(&rules, &m.workspace.view, &m.workspace.parsed_files, top);
    }

    /// Start the Scan painting the rows `recompute_highlight_paints` left
    /// for it, if it left any. The rows around the top row are read first.
    pub(crate) fn start_paint_scan(&mut self, cx: &mut Context<Self>) {
        let top = self.top_row_anchor().map_or(0, |a| a.row);
        let epoch = self.model.workspace.rows_epoch;
        let m = &mut self.model;
        let Some(run) = m.query.start_paint_scan(&m.workspace.view, &m.workspace.parsed_files, top) else { return };
        let generation = run.generation;
        let (tx, updates) = async_channel::unbounded();
        cx.background_executor()
            .spawn(async move {
                run.run(&|painted| {
                    let _ = tx.try_send(painted);
                });
            })
            .detach();
        cx.spawn(async move |this, cx| {
            while let Ok(painted) = updates.recv().await {
                let go_on = this.update(cx, |this, cx| this.paint_scan_found(generation, epoch, painted, cx)).unwrap_or(false);
                if !go_on {
                    break;
                }
            }
        })
        .detach();
    }

    /// What the paint Scan `generation` read; whether to go on listening.
    fn paint_scan_found(&mut self, generation: u64, epoch: u64, painted: Result<log_core::ui_model::query::highlight::Painted, String>, cx: &mut Context<Self>) -> bool {
        let current_epoch = self.model.workspace.rows_epoch;
        match self.model.query.paint_scan_found(generation, epoch, current_epoch, painted) {
            PaintFound::Stale => false,
            PaintFound::Again => {
                self.recompute_highlight_paints();
                self.start_paint_scan(cx);
                cx.notify();
                false
            }
            PaintFound::Progress => {
                cx.notify();
                true
            }
            PaintFound::Done => {
                cx.notify();
                false
            }
        }
    }

    /// Whether a Scan is painting rows.
    pub fn paint_is_scanning(&self) -> bool {
        self.model.query.paint_is_scanning()
    }

    /// Paint the rows from `from` on, appended after the rows painted, and
    /// count them in the rules' counts. False when the paints did not cover
    /// the rows before `from` (the caller paints everything again).
    pub(crate) fn extend_highlight_paints(&mut self, from: usize) -> bool {
        let rules = self.highlight_rules().to_vec();
        let m = &mut self.model;
        m.query.extend_highlight_paints(&rules, &m.workspace.view, &m.workspace.parsed_files, from)
    }

    fn rules_changed(&mut self, cx: &mut Context<Self>) {
        self.recompute_highlight_paints();
        self.start_paint_scan(cx);
        self.schedule_session_save(cx);
        cx.notify();
    }

    /// Add a rule at the end of the list (lowest priority).
    pub fn add_highlight_rule(
        &mut self,
        column: &str,
        values: &[String],
        custom: &[String],
        color: HighlightColor,
        cx: &mut Context<Self>,
    ) -> Result<(), RuleError> {
        let Some(project) = self.active_project_mut() else { return Ok(()) };
        let id = next_rule_id(&project.highlight_rules);
        let rule = HighlightRule::new(id, column, values, custom, color.clone())?;
        project.highlight_rules.push(rule);
        project.recent_colors.push(color);
        self.rules_changed(cx);
        Ok(())
    }

    /// "Highlight rows where <column> = <value>" from the menu of a cell: a
    /// normal rule with the next color of the palette. On MESSAGE the text is a
    /// Custom Value.
    pub fn highlight_rows_where(&mut self, column: &str, value: &str, cx: &mut Context<Self>) {
        let color = next_rule_color(self.highlight_rules().len());
        let (values, custom) = if column == MESSAGE_COLUMN {
            (Vec::new(), vec![value.to_string()])
        } else {
            (vec![value.to_string()], Vec::new())
        };
        let _ = self.add_highlight_rule(column, &values, &custom, color, cx);
    }

    pub fn remove_highlight_rule(&mut self, id: u64, cx: &mut Context<Self>) {
        if let Some(project) = self.active_project_mut() {
            project.highlight_rules.retain(|r| r.id != id);
        }
        self.rules_changed(cx);
    }

    pub fn toggle_highlight_rule(&mut self, id: u64, cx: &mut Context<Self>) {
        if let Some(rule) = self.active_project_mut().and_then(|p| p.highlight_rules.iter_mut().find(|r| r.id == id)) {
            rule.enabled = !rule.enabled;
        }
        self.rules_changed(cx);
    }

    pub fn set_highlight_rule_color(&mut self, id: u64, color: HighlightColor, cx: &mut Context<Self>) {
        if let Some(project) = self.active_project_mut() {
            if let Some(rule) = project.highlight_rules.iter_mut().find(|r| r.id == id) {
                rule.color = color.clone();
            }
            project.recent_colors.push(color);
        }
        self.rules_changed(cx);
    }

    /// Move a rule to a new place in the priority order.
    pub fn move_highlight_rule(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        if let Some(project) = self.active_project_mut() {
            move_rule(&mut project.highlight_rules, from, to);
        }
        self.rules_changed(cx);
    }
}

impl AppView {
    /// The columns a rule can use, in the order of the Filter: every
    /// Filterable Column (the Source Column included) and MESSAGE. Never
    /// TIMESTAMP.
    pub fn rule_columns(&self) -> Vec<(String, String)> {
        let mut columns: Vec<(String, String)> = self
            .index()
            .columns_in_use()
            .map(|c| (c.key.clone(), c.label.clone()))
            .collect();
        columns.push((MESSAGE_COLUMN.to_string(), "Message".to_string()));
        columns
    }

    /// "+" on the Highlights header: the New rule form. One already open
    /// keeps what was entered.
    pub fn open_rule_form(&mut self, cx: &mut Context<Self>) {
        if self.model.query.rule_form.is_some() {
            return;
        }
        let count = self.highlight_rules().len();
        self.model.query.open_rule_form(count);
        cx.notify();
    }

    pub fn cancel_rule_form(&mut self, cx: &mut Context<Self>) {
        self.model.query.cancel_rule_form();
        cx.notify();
    }

    pub fn rule_form_pick_column(&mut self, key: &str, cx: &mut Context<Self>) {
        self.model.query.rule_form_pick_column(key);
        cx.notify();
    }

    pub fn rule_form_toggle_value(&mut self, value: &str, cx: &mut Context<Self>) {
        self.model.query.rule_form_toggle_value(value);
        cx.notify();
    }

    /// Add a Custom Value to the form. Blank or repeated text is ignored.
    pub fn rule_form_add_custom(&mut self, text: &str, cx: &mut Context<Self>) -> bool {
        let added = self.model.query.rule_form_add_custom(text);
        if added {
            cx.notify();
        }
        added
    }

    pub fn rule_form_remove_custom(&mut self, text: &str, cx: &mut Context<Self>) {
        self.model.query.rule_form_remove_custom(text);
        cx.notify();
    }

    pub fn rule_form_set_color(&mut self, color: HighlightColor, cx: &mut Context<Self>) {
        self.model.query.rule_form_set_color(color);
        cx.notify();
    }

    /// Make the rule: it goes at the end of the list.
    pub fn rule_form_submit(&mut self, cx: &mut Context<Self>) {
        let Some((column, values, custom, color)) = self.model.query.rule_form_submit() else {
            cx.notify();
            return;
        };
        let result = self.add_highlight_rule(&column, &values, &custom, color, cx);
        self.model.query.rule_form_submitted(result);
        cx.notify();
    }
}
