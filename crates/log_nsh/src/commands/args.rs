//! What a Command of the Command Palette takes when it runs with `args`
//! instead of asking (openspec agent-group-mcp, design decisions 4 and 5;
//! tasks 4.1 `Arg`, 4.2).
//!
//! A Command that asks the user (a dialog, a picker, a field) declares its
//! arguments as `args: &'static [Arg]`. The same list gives the JSON schema
//! `list_commands` shows ([`schema`]) and checks the `args` of `run_command`
//! before anything runs ([`check`]): an argument it does not take, one of the
//! wrong type, one required and missing. Every problem is named in one error,
//! so an agent fixes its call at once.
//!
//! (Here with the Terminal Commands' module for now; it is about the Command
//! Palette's Commands, `palette_ui::Command`.)

// Used once `Command` takes `args` and `run_command` checks them (tasks 4.1, 7.4).
#![allow(dead_code)]

use serde_json::{Map, Value, json};

/// One argument of a Command: `&'static` data, so a Command declares
/// `args: &'static [Arg]` in a `const` or `static`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Arg {
    /// Its key in `args` (`snake_case`: `time`, `column`, `rows`).
    pub name: &'static str,
    pub kind: ArgKind,
    /// `run_command` without it is refused (a Shortcut asks for it instead).
    pub required: bool,
    /// What it is, for the agent: the schema's `description`.
    pub desc: &'static str,
}

impl Arg {
    /// An argument the Command cannot run without.
    pub const fn required(name: &'static str, kind: ArgKind, desc: &'static str) -> Arg {
        Arg { name, kind, required: true, desc }
    }

    /// An argument the Command can do without.
    pub const fn optional(name: &'static str, kind: ArgKind, desc: &'static str) -> Arg {
        Arg { name, kind, required: false, desc }
    }
}

/// What an argument's value is. Each is one JSON type, checked by [`check`];
/// what it means (a time that parses, a path that exists, a row in range) is
/// the Command's to check, as it is for what the user types.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArgKind {
    /// Any text (a Search Expression, a name).
    Text,
    /// A whole number (a row, a count).
    Int,
    /// Any number (a setting's size).
    Number,
    /// `true` or `false`.
    Bool,
    /// One of these words (a column, a Level, a theme's mode).
    OneOf(&'static [&'static str]),
    /// A file or folder on this machine (absolute, or `~/`).
    Path,
    /// Several paths (files to open, to add to a Log Space).
    Paths,
    /// A color as `#rrggbb` or `#rrggbbaa`.
    Color,
    /// A time of the log, as the Go to Time field takes it (`10:00:07`,
    /// `2026-12-14 10:00:07.250`).
    Time,
    /// Several texts (values of a column to show or hide).
    Texts,
    /// Several whole numbers (rows).
    Ints,
    /// A text, a number or `true`/`false` (a setting's value, whatever its
    /// kind).
    Scalar,
}

impl ArgKind {
    /// What the error says it must be.
    fn named(self) -> String {
        match self {
            ArgKind::Text => "a text".into(),
            ArgKind::Int => "a whole number".into(),
            ArgKind::Number => "a number".into(),
            ArgKind::Bool => "true or false".into(),
            ArgKind::OneOf(words) => format!("one of {}", words.join(", ")),
            ArgKind::Path => "a path".into(),
            ArgKind::Paths => "a list of paths".into(),
            ArgKind::Color => "a color as #rrggbb or #rrggbbaa".into(),
            ArgKind::Time => "a time as text (10:00:07)".into(),
            ArgKind::Texts => "a list of texts".into(),
            ArgKind::Ints => "a list of whole numbers".into(),
            ArgKind::Scalar => "a text, a number or true/false".into(),
        }
    }

    /// Whether `v` is of this kind.
    fn fits(self, v: &Value) -> bool {
        match self {
            ArgKind::Text | ArgKind::Time => v.is_string(),
            ArgKind::Int => v.is_i64() || v.is_u64(),
            ArgKind::Number => v.is_number(),
            ArgKind::Bool => v.is_boolean(),
            ArgKind::OneOf(words) => v.as_str().is_some_and(|s| words.contains(&s)),
            ArgKind::Path => v.as_str().is_some_and(|s| !s.trim().is_empty()),
            ArgKind::Paths => {
                v.as_array().is_some_and(|a| a.iter().all(|p| p.as_str().is_some_and(|s| !s.trim().is_empty())))
            }
            ArgKind::Color => v.as_str().is_some_and(is_color),
            ArgKind::Texts => v.as_array().is_some_and(|a| a.iter().all(Value::is_string)),
            ArgKind::Ints => v.as_array().is_some_and(|a| a.iter().all(|n| n.is_i64() || n.is_u64())),
            ArgKind::Scalar => v.is_string() || v.is_number() || v.is_boolean(),
        }
    }

    /// The JSON schema of a value of this kind (no description).
    fn schema(self) -> Value {
        match self {
            ArgKind::Text => json!({ "type": "string" }),
            ArgKind::Int => json!({ "type": "integer" }),
            ArgKind::Number => json!({ "type": "number" }),
            ArgKind::Bool => json!({ "type": "boolean" }),
            ArgKind::OneOf(words) => json!({ "type": "string", "enum": words }),
            ArgKind::Path => json!({ "type": "string", "minLength": 1 }),
            ArgKind::Paths => json!({ "type": "array", "items": { "type": "string", "minLength": 1 } }),
            ArgKind::Color => json!({ "type": "string", "pattern": "^#([0-9a-fA-F]{6}|[0-9a-fA-F]{8})$" }),
            ArgKind::Time => json!({ "type": "string" }),
            ArgKind::Texts => json!({ "type": "array", "items": { "type": "string" } }),
            ArgKind::Ints => json!({ "type": "array", "items": { "type": "integer" } }),
            ArgKind::Scalar => json!({ "type": ["string", "number", "boolean"] }),
        }
    }
}

/// `#rrggbb` or `#rrggbbaa`.
fn is_color(s: &str) -> bool {
    s.strip_prefix('#').is_some_and(|h| matches!(h.len(), 6 | 8) && h.chars().all(|c| c.is_ascii_hexdigit()))
}

/// The JSON schema of `args` for a Command taking `args` (what
/// `list_commands` shows): an object of these properties, the required ones
/// listed, no other property. `None` when it takes none (`list_commands`
/// then leaves `args` out).
pub fn schema(args: &[Arg]) -> Option<Value> {
    if args.is_empty() {
        return None;
    }
    let mut properties = Map::new();
    for a in args {
        let mut p = a.kind.schema();
        if !a.desc.is_empty() {
            p["description"] = Value::from(a.desc);
        }
        properties.insert(a.name.to_string(), p);
    }
    let required: Vec<&str> = args.iter().filter(|a| a.required).map(|a| a.name).collect();
    Some(json!({
        "type": "object",
        "properties": properties,
        "required": required,
        "additionalProperties": false,
    }))
}

/// Checks `given` (the `args` of a call; `None` or `null` for none) against
/// what the Command takes, before anything runs. The error names every
/// argument at fault: those it does not take, those of the wrong type, the
/// required ones missing. `null` counts as not given.
pub fn check(given: Option<&Value>, args: &[Arg]) -> Result<(), String> {
    let empty = Map::new();
    let given = match given {
        None | Some(Value::Null) => &empty,
        Some(Value::Object(m)) => m,
        Some(_) => return Err("`args` must be an object of named arguments".into()),
    };
    let mut wrong = Vec::new();
    for (name, v) in given {
        match args.iter().find(|a| a.name == name) {
            None => wrong.push(format!("no argument `{name}`")),
            Some(_) if v.is_null() => {}
            Some(a) if !a.kind.fits(v) => wrong.push(format!("`{name}` must be {}", a.kind.named())),
            Some(_) => {}
        }
    }
    let missing: Vec<String> = args
        .iter()
        .filter(|a| a.required && given.get(a.name).is_none_or(Value::is_null))
        .map(|a| format!("`{}`", a.name))
        .collect();
    if !missing.is_empty() {
        wrong.push(format!("missing {}", missing.join(", ")));
    }
    if wrong.is_empty() {
        return Ok(());
    }
    let takes = if args.is_empty() {
        "it takes no arguments".to_string()
    } else {
        format!("it takes {}", args.iter().map(|a| a.name).collect::<Vec<_>>().join(", "))
    };
    Err(format!("{} ({takes})", wrong.join("; ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    const GO_TO_TIME: &[Arg] = &[Arg::required("time", ArgKind::Time, "The time to go to.")];

    const FILTER: &[Arg] = &[
        Arg::required("column", ArgKind::OneOf(&["level", "tag", "pid"]), "The column."),
        Arg::optional("show", ArgKind::Texts, "Values to show."),
        Arg::optional("rows", ArgKind::Ints, ""),
        Arg::optional("color", ArgKind::Color, "A color."),
        Arg::optional("on", ArgKind::Bool, ""),
    ];

    #[test]
    fn the_schema_lists_each_argument_and_the_required_ones() {
        let s = schema(FILTER).unwrap();
        assert_eq!(s["type"], "object");
        assert_eq!(s["additionalProperties"], false);
        assert_eq!(s["required"], json!(["column"]));
        assert_eq!(s["properties"]["column"]["enum"], json!(["level", "tag", "pid"]));
        assert_eq!(s["properties"]["column"]["description"], "The column.");
        assert_eq!(s["properties"]["show"]["items"]["type"], "string");
        assert_eq!(s["properties"]["rows"]["items"]["type"], "integer");
        assert!(s["properties"]["rows"].get("description").is_none(), "no empty description");
        assert_eq!(s["properties"]["on"]["type"], "boolean");
        assert_eq!(schema(GO_TO_TIME).unwrap()["required"], json!(["time"]));
    }

    #[test]
    fn no_arguments_no_schema() {
        assert_eq!(schema(&[]), None);
    }

    #[test]
    fn right_args_pass() {
        assert_eq!(check(Some(&json!({ "time": "10:00:07" })), GO_TO_TIME), Ok(()));
        let ok = json!({ "column": "level", "show": ["ERROR"], "rows": [1, 2], "color": "#ff8800", "on": true });
        assert_eq!(check(Some(&ok), FILTER), Ok(()));
        // Optional ones may be left out or null.
        assert_eq!(check(Some(&json!({ "column": "tag", "color": null })), FILTER), Ok(()));
        // None taken, none given.
        assert_eq!(check(None, &[]), Ok(()));
        assert_eq!(check(Some(&Value::Null), &[]), Ok(()));
        assert_eq!(check(Some(&json!({})), &[]), Ok(()));
    }

    /// The spec's scenario: `{"when": "10:00"}` to Go to Time says there is
    /// no `when` and `time` is missing.
    #[test]
    fn an_unknown_argument_and_a_missing_one_are_both_named() {
        let e = check(Some(&json!({ "when": "10:00" })), GO_TO_TIME).unwrap_err();
        assert!(e.contains("no argument `when`"), "{e}");
        assert!(e.contains("missing `time`"), "{e}");
        assert!(e.contains("it takes time"), "{e}");
    }

    #[test]
    fn missing_required_args_are_named() {
        let e = check(None, GO_TO_TIME).unwrap_err();
        assert!(e.contains("missing `time`"), "{e}");
        let e = check(Some(&json!({ "time": null })), GO_TO_TIME).unwrap_err();
        assert!(e.contains("missing `time`"), "{e}");
    }

    #[test]
    fn wrong_types_are_named() {
        let e = check(Some(&json!({ "time": 10 })), GO_TO_TIME).unwrap_err();
        assert!(e.contains("`time` must be a time"), "{e}");
        let bad = json!({ "column": "nope", "show": "ERROR", "rows": [1, "2"], "color": "red", "on": "yes" });
        let e = check(Some(&bad), FILTER).unwrap_err();
        for name in ["column", "show", "rows", "color", "on"] {
            assert!(e.contains(&format!("`{name}` must be")), "{name}: {e}");
        }
        assert!(e.contains("one of level, tag, pid"), "{e}");
        assert!(!e.contains("missing"), "column was given: {e}");
    }

    #[test]
    fn args_must_be_an_object() {
        assert!(check(Some(&json!(["10:00"])), GO_TO_TIME).unwrap_err().contains("must be an object"));
        assert!(check(Some(&json!("10:00")), GO_TO_TIME).is_err());
    }

    #[test]
    fn a_command_with_no_arguments_refuses_any() {
        let e = check(Some(&json!({ "x": 1 })), &[]).unwrap_err();
        assert!(e.contains("no argument `x`") && e.contains("it takes no arguments"), "{e}");
    }

    #[test]
    fn each_kind_fits_its_json() {
        let cases: &[(ArgKind, Value, bool)] = &[
            (ArgKind::Text, json!("a"), true),
            (ArgKind::Text, json!(1), false),
            (ArgKind::Int, json!(-3), true),
            (ArgKind::Int, json!(3.5), false),
            (ArgKind::Number, json!(3.5), true),
            (ArgKind::Number, json!("3"), false),
            (ArgKind::Path, json!("~/logs/a.log"), true),
            (ArgKind::Path, json!(" "), false),
            (ArgKind::Paths, json!(["/a", "/b"]), true),
            (ArgKind::Paths, json!(["/a", ""]), false),
            (ArgKind::Color, json!("#A0b1C2"), true),
            (ArgKind::Color, json!("#A0b1C2ff"), true),
            (ArgKind::Color, json!("#abc"), false),
            (ArgKind::Ints, json!([]), true),
            (ArgKind::Ints, json!([1.5]), false),
            (ArgKind::Scalar, json!(true), true),
            (ArgKind::Scalar, json!(2), true),
            (ArgKind::Scalar, json!("x"), true),
            (ArgKind::Scalar, json!([1]), false),
        ];
        for (kind, v, fits) in cases {
            assert_eq!(kind.fits(v), *fits, "{kind:?} of {v}");
        }
    }
}
