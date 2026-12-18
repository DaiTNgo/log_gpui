//! Compare's Commands: "Compare: New…" (the picker, or a Compare tab at
//! once from arguments), "Compare: Next Difference" and "Previous Difference".

use crate::cmd_args::{Arg, ArgKind};
use crate::cmd_ctx::Ctx;
use crate::saved::{CompareSide, CompareSpec, StartKeyword};
use crate::state::*;
use serde_json::{Value, json};

/// What Compare: New… takes instead of the picker.
pub const NEW_ARGS: &[Arg] = &[
    Arg::required("keyword", ArgKind::Text, "The Start Keyword: a Run starts at each line that contains it (like Search)."),
    Arg::optional("regex", ArgKind::Bool, "The keyword is a regular expression (default false)."),
    Arg::optional("left_run", ArgKind::Int, "The Run on the left, counted from 1 (left out: the latest without an ERROR)."),
    Arg::optional("right_run", ArgKind::Int, "The Run on the right, counted from 1 (left out: the latest with an ERROR)."),
    Arg::optional("left", ArgKind::Int, "The id of the Log Space on the left (left out: the one the target's tab shows)."),
    Arg::optional("right", ArgKind::Int, "The id of the Log Space on the right (left out: the left's)."),
];

fn int(cx: &Ctx, name: &str) -> Option<i64> {
    cx.arg(name).and_then(Value::as_i64)
}

/// Compare: New…: without arguments the picker shows; with them the Compare tab opens
/// at once (it reads the Log Spaces in the background and says if a Run is not there).
pub fn new(cx: &Ctx) -> Result<Value, String> {
    let w = cx.w;
    let shown = || cx.tab_view().ok().and_then(|v| v.file.with_untracked(|f| f.as_ref().map(|f| f.id)));
    if !cx.has_args() {
        let w = cx.window()?;
        super::picker::open(w, shown());
        return Ok(Value::Null);
    }
    let keyword = cx.text("keyword").map(str::trim).filter(|k| !k.is_empty()).ok_or("`keyword` is empty")?.to_string();
    let regex = cx.flag("regex").unwrap_or(false);
    let space = |name: &str, fallback: Option<u64>| -> Result<u64, String> {
        let id = int(cx, name).map(|i| i as u64).or(fallback).ok_or_else(|| "no Log Space is shown: give `left`".to_string())?;
        w.spaces.with_untracked(|v| v.iter().any(|e| e.id == id)).then_some(id).ok_or_else(|| format!("there is no Log Space {id}"))
    };
    let left = space("left", shown())?;
    let right = space("right", Some(left))?;
    let run = |name: &str| -> Result<Option<usize>, String> {
        match int(cx, name) {
            None => Ok(None),
            Some(n) if n >= 1 => Ok(Some(n as usize - 1)),
            Some(_) => Err(format!("`{name}` counts Runs from 1")),
        }
    };
    let (Some(l), Some(r)) = (run("left_run")?, run("right_run")?) else {
        return Err("give `left_run` and `right_run`: the Runs are counted from 1 (the picker lists them)".to_string());
    };
    let kw = StartKeyword { text: keyword, regex };
    let spec = CompareSpec { id: super::next_id(w), left: CompareSide { space: left, keyword: kw.clone(), run: l }, right: CompareSide { space: right, keyword: kw, run: r } };
    let id = spec.id;
    super::open(w, spec);
    Ok(json!({ "compare": id }))
}

/// The Compare tab shown, for Next / Previous Difference.
fn shown_tab(cx: &Ctx) -> Result<u64, String> {
    let w = cx.window()?;
    match w.page.get_untracked() {
        Some(Page::Compare(id)) => Ok(id),
        _ => Err("no Compare tab is shown".to_string()),
    }
}

pub fn next(cx: &Ctx) -> Result<Value, String> {
    let id = shown_tab(cx)?;
    super::step(cx.w, id, true);
    Ok(Value::Null)
}

pub fn previous(cx: &Ctx) -> Result<Value, String> {
    let id = shown_tab(cx)?;
    super::step(cx.w, id, false);
    Ok(Value::Null)
}
