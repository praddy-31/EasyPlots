//! Suggestions while typing a command in the launcher: plot types first, then files, then
//! columns inside `x=`/`y=`, option names and option values.
//!
//! The launcher sends the text and cursor position; this returns what could go there and
//! which part of the text a chosen suggestion replaces.

use crate::command::TypedWord;
use crate::data::ReadOptions;
use crate::options::{self, Level, OptionSpec};
use crate::search::filter;
use crate::spec::PlotKind;

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Completion {
    /// Byte range of the text that a suggestion replaces.
    pub start: usize,
    pub end: usize,
    pub items: Vec<Suggestion>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Suggestion {
    /// Shown in the list.
    pub label: String,
    /// Put into the text.
    pub insert: String,
    /// Grey hint on the right (column type, what an option does).
    pub detail: String,
}

/// Where completion gets files and columns from (the launcher's file index and CSV cache).
pub trait Source {
    /// File names as they should be typed, best match first.
    fn files(&mut self, query: &str, limit: usize) -> Vec<String>;
    /// Column names and kinds ("numbers", "dates", "text") of a file as typed, read with
    /// that layer's `skiplines=` and `sheet=`.
    fn columns(&mut self, file: &str, read: &ReadOptions) -> Option<Vec<(String, String)>>;
    /// Saved plots (for `again`), as they should be typed, newest first.
    fn plots(&mut self, _query: &str, _limit: usize) -> Vec<String> {
        Vec::new()
    }
    /// Style file names (for `--style=`).
    fn styles(&mut self) -> Vec<String> {
        Vec::new()
    }
    /// Presets as (name, command).
    fn presets(&mut self) -> Vec<(String, String)> {
        Vec::new()
    }
}

const LIMIT: usize = 40;

fn offered_options() -> Vec<(String, &'static str, Option<&'static OptionSpec>)> {
    let (local, figure): (Vec<_>, Vec<_>) =
        options::listed().partition(|(_, _, o)| o.level != Level::Figure);
    let some = |v: Vec<(String, &'static str, &'static OptionSpec)>| {
        v.into_iter().map(|(label, help, o)| (label, help, Some(o)))
    };
    some(local)
        .chain([
            ("+".to_owned(), "overlay another file", None),
            (";".to_owned(), "start another panel", None),
        ])
        .chain(some(figure))
        .collect()
}

/// A few values that need a word of explanation in the list.
fn value_note(key: &str, value: &str) -> &'static str {
    match (key, value) {
        ("cross", "curves") => "where the curves cross each other · or type a level: cross=50",
        ("fitnames", "columns") => "yield = 89 − 13.2·dose (the default)",
        ("fitnames", "labels") => "the names in xlabel= and ylabel=, units left out",
        _ => "",
    }
}

fn is_type(w: &str) -> bool {
    PlotKind::from_name(w).is_some()
}

fn type_items(typed: &str, detail: Option<&str>) -> Vec<Suggestion> {
    let names = PlotKind::ALL.map(PlotKind::name);
    filter(&names, typed)
        .into_iter()
        .map(|k| Suggestion {
            label: k.to_owned(),
            insert: format!("{k} "),
            detail: detail.map_or_else(
                || {
                    PlotKind::from_name(k)
                        .map_or("", PlotKind::describe)
                        .to_owned()
                },
                str::to_owned,
            ),
        })
        .collect()
}

pub fn complete(input: &str, cursor: usize, src: &mut dyn Source) -> Completion {
    let mut cursor = cursor.min(input.len());
    while !input.is_char_boundary(cursor) {
        cursor -= 1;
    }
    let all = crate::command::typed_words(input);
    let current = all
        .iter()
        .position(|w| w.span.start < cursor && cursor <= w.span.end);
    let (start, end, typed, before): (usize, usize, String, &[TypedWord]) = match current {
        Some(i) => {
            let w = &all[i];
            (
                w.span.start,
                w.span.end,
                input[w.span.start..cursor].to_owned(),
                &all[..i],
            )
        }
        None => {
            let i = all
                .iter()
                .position(|w| w.span.start >= cursor)
                .unwrap_or(all.len());
            (cursor, cursor, String::new(), &all[..i])
        }
    };
    let typed_clean: String = typed.chars().filter(|c| *c != '"' && *c != '\'').collect();

    let mut expect_type = true;
    let mut expect_file = false;
    let mut file: Option<String> = None;
    let mut file_at = 0;
    let mut kind: Option<PlotKind> = None;
    let mut panel_kind: Option<PlotKind> = None;
    for (i, w) in before.iter().enumerate() {
        let t = w.text.as_str();
        if t == "+" {
            expect_type = true;
            expect_file = true;
            kind = panel_kind;
        } else if t == ";" {
            expect_type = true;
            expect_file = false;
            panel_kind = None;
        } else if expect_type && is_type(t) {
            kind = PlotKind::from_name(t);
            if panel_kind.is_none() {
                panel_kind = kind;
            }
            expect_type = false;
            expect_file = true;
        } else if expect_file && !t.contains('=') && !t.starts_with("--") {
            file = Some(t.to_owned());
            file_at = i;
            expect_type = false;
            expect_file = false;
        } else {
            expect_type = false;
        }
    }

    let done = |items: Vec<Suggestion>| Completion { start, end, items };

    if before.is_empty() {
        let mut items = type_items(&typed_clean, None);
        for (word, detail) in [
            ("again", "edit a saved plot"),
            ("preset", "a saved preset with another file"),
        ] {
            if !typed_clean.is_empty() && word.starts_with(&typed_clean.to_ascii_lowercase()) {
                items.push(Suggestion {
                    label: word.into(),
                    insert: format!("{word} "),
                    detail: detail.into(),
                });
            }
        }
        return done(items);
    }
    if before[0].text.eq_ignore_ascii_case("preset") {
        if before.len() == 1 {
            let presets = src.presets();
            let names: Vec<&str> = presets.iter().map(|(n, _)| n.as_str()).collect();
            return done(
                filter(&names, &typed_clean)
                    .into_iter()
                    .map(|n| Suggestion {
                        label: n.to_owned(),
                        insert: format!("{n} "),
                        detail: presets
                            .iter()
                            .find(|p| p.0 == n)
                            .map(|p| p.1.clone())
                            .unwrap_or_default(),
                    })
                    .collect(),
            );
        }
        if before.len() == 2 {
            return done(
                src.files(&typed_clean, LIMIT)
                    .into_iter()
                    .map(|f| Suggestion {
                        insert: quote_if_needed(&f),
                        detail: file_detail(&f),
                        label: f,
                    })
                    .collect(),
            );
        }
        return done(Vec::new());
    }
    if before[0].text.eq_ignore_ascii_case("again") {
        if before.len() > 1 {
            return done(Vec::new());
        }
        return done(
            src.plots(&typed_clean, LIMIT)
                .into_iter()
                .map(|p| Suggestion {
                    insert: quote_if_needed(&p),
                    label: p,
                    detail: "saved plot".into(),
                })
                .collect(),
        );
    }
    if expect_type && !expect_file {
        return done(type_items(&typed_clean, Some("plot type for this panel")));
    }

    if expect_file && !typed_clean.contains('=') && !typed_clean.starts_with('-') {
        let mut items: Vec<Suggestion> = Vec::new();
        if expect_type {
            items.extend(type_items(&typed_clean, Some("plot type for this layer")));
        }
        items.extend(
            src.files(&typed_clean, LIMIT)
                .into_iter()
                .map(|f| Suggestion {
                    insert: format!("{} ", quote_if_needed(&f)),
                    detail: file_detail(&f),
                    label: f,
                }),
        );
        return done(items);
    }

    if let Some((key, value)) = typed_clean.split_once('=') {
        let part_starts = current.map_or(&[][..], |i| all[i].part_starts.as_slice());
        let key_lower = key.to_ascii_lowercase();
        if let Some(k) = kind
            && !key_lower.starts_with('-')
            && let Some((_, _, o)) =
                options::listed().find(|(o, _, _)| o.trim_end_matches('=') == key_lower)
            && !(o.fits)(k)
        {
            return done(vec![Suggestion {
                label: format!("{key_lower}= isn't used by {}", k.name()),
                insert: typed.clone(),
                detail: String::new(),
            }]);
        }
        if matches!(key_lower.as_str(), "peaks" | "dips" | "onset") {
            let panel_from = before
                .iter()
                .rposition(|w| w.text == ";")
                .map_or(0, |i| i + 1);
            let mut curves: Vec<String> = Vec::new();
            for w in &before[panel_from..] {
                if let Some(ys) = w.text.strip_prefix("y=") {
                    for y in ys.split(',') {
                        let y = y.trim_matches(|c| c == '"' || c == '\'').to_owned();
                        if !y.is_empty() && !curves.contains(&y) {
                            curves.push(y);
                        }
                    }
                }
            }
            let names: Vec<&str> = curves.iter().map(String::as_str).collect();
            let (prefix, part) = split_list(input, cursor, part_starts);
            let part = part.as_str();
            return done(
                filter(&names, part)
                    .into_iter()
                    .map(|n| Suggestion {
                        label: n.to_owned(),
                        insert: format!("{key}={prefix}{} ", quote_if_needed(n)),
                        detail: "only this curve (a number: how many)".into(),
                    })
                    .collect(),
            );
        }
        let multi = matches!(key_lower.as_str(), "y" | "err" | "yerr");
        let listed = multi || matches!(key_lower.as_str(), "x" | "xerr");
        let numeric = matches!(key_lower.as_str(), "err" | "yerr" | "xerr" | "z" | "c");
        if listed || key_lower == "z" || key_lower == "by" || key_lower == "c" {
            let mut read = ReadOptions::default();
            let mut has_stat = false;
            for w in all[file_at..].iter().skip(1) {
                let t = w.text.trim_matches(|c| c == '"' || c == '\'');
                if t == "+" || t == ";" {
                    break;
                }
                if let Some((k, v)) = t.split_once('=') {
                    let v = v.trim_matches(|c| c == '"' || c == '\'');
                    match k.to_ascii_lowercase().as_str() {
                        "skiplines" => read.skip = v.parse().unwrap_or(0),
                        "sheet" => read.sheet = Some(v.to_owned()),
                        "stat" => has_stat = true,
                        _ => {}
                    }
                }
            }
            let mut columns = file
                .as_deref()
                .and_then(|f| src.columns(f, &read))
                .unwrap_or_default();
            if numeric {
                columns.retain(|(_, kind)| kind == "numbers");
            }
            let (prefix, part) = if listed {
                split_list(input, cursor, part_starts)
            } else {
                ("", value.to_owned())
            };
            let part = part.as_str();
            let names: Vec<&str> = columns.iter().map(|(n, _)| n.as_str()).collect();
            let mut spread: Vec<Suggestion> = Vec::new();
            if has_stat && matches!(key_lower.as_str(), "err" | "yerr") {
                let words = [
                    ("sd", "standard deviation of each group"),
                    ("sem", "standard error of the mean"),
                    ("ci95", "95% confidence interval"),
                    ("iqr", "quartiles (Q1 to Q3)"),
                ];
                spread = words
                    .iter()
                    .filter(|(w, _)| w.starts_with(&part.to_ascii_lowercase()))
                    .map(|(w, d)| Suggestion {
                        label: (*w).to_owned(),
                        insert: format!("{key}={prefix}{w} "),
                        detail: (*d).to_owned(),
                    })
                    .collect();
            }
            let items = filter(&names, part)
                .into_iter()
                .map(|name| {
                    let kind = columns
                        .iter()
                        .find(|(n, _)| n == name)
                        .map(|(_, k)| k.clone())
                        .unwrap_or_default();
                    let tail = if multi || !prefix.is_empty() { "" } else { " " };
                    Suggestion {
                        label: name.to_owned(),
                        insert: format!("{key}={prefix}{}{tail}", quote_if_needed(name)),
                        detail: kind,
                    }
                })
                .collect::<Vec<_>>();
            let mut items = items;
            if !spread.is_empty() {
                spread.extend(items);
                items = spread;
            }
            if multi && let Some(name) = names.iter().find(|n| n.eq_ignore_ascii_case(part.trim()))
            {
                let insert = format!("{key}={prefix}{},", quote_if_needed(name));
                items.insert(
                    1.min(items.len()),
                    Suggestion {
                        label: format!("{name}, …"),
                        insert,
                        detail: "add another column (one line each)".into(),
                    },
                );
            }
            return done(items);
        }
        if key_lower == "--style" {
            let styles = src.styles();
            let names: Vec<&str> = styles.iter().map(String::as_str).collect();
            return done(
                filter(&names, value)
                    .into_iter()
                    .map(|v| Suggestion {
                        label: v.to_owned(),
                        insert: format!("{key}={} ", quote_if_needed(v)),
                        detail: "style file".into(),
                    })
                    .collect(),
            );
        }
        let is_colour = key_lower == "color" || key_lower == "colour";
        let listed =
            is_colour || key_lower == "style" || key_lower == "dash" || key_lower == "marker";
        let (prefix, value) = if listed {
            split_list(input, cursor, part_starts)
        } else {
            ("", value.to_owned())
        };
        let value = value.as_str();
        let items = filter(&options::values(&key_lower), value)
            .into_iter()
            .map(|v| Suggestion {
                label: v.to_owned(),
                insert: format!("{key}={prefix}{} ", quote_if_needed(v)),
                detail: if is_colour {
                    crate::spec::Color::parse(v)
                        .map(|c| c.hex())
                        .unwrap_or_default()
                } else {
                    value_note(&key_lower, v).to_owned()
                },
            })
            .collect();
        return done(items);
    }

    let offered = offered_options();
    let names: Vec<&str> = offered
        .iter()
        .filter(|(_, _, o)| kind.is_none_or(|k| o.is_none_or(|o| (o.fits)(k))))
        .map(|(label, _, _)| label.as_str())
        .collect();
    let panel_from = all
        .iter()
        .rposition(|w| w.text == ";" && w.span.end <= cursor)
        .map_or(0, |i| i + 1);
    let panel_words: Vec<&str> = all[panel_from..]
        .iter()
        .take_while(|w| w.text != ";")
        .map(|w| w.text.as_str())
        .collect();
    let written = |w: &str| {
        all.iter().any(|x| {
            let t = x.text.to_ascii_lowercase();
            t == w || (w.ends_with('=') && t.starts_with(w))
        })
    };
    let clash = |o: &str| match o {
        "marker=" => written("markers"),
        "markers" => written("marker="),
        "legend=" => written("--legend="),
        "--legend=" => written("legend="),
        _ => false,
    };
    let names: Vec<&str> = names.into_iter().filter(|o| !clash(o)).collect();
    let items = filter(&names, &typed_clean)
        .into_iter()
        .map(|o| {
            let (detail, option) = offered
                .iter()
                .find(|(label, _, _)| label == o)
                .map_or(("", None), |(_, help, option)| (*help, *option));
            let need = option
                .and_then(|o| o.needs)
                .filter(|n| !n.met_by(&panel_words));
            let detail = match need.map(|n| n.shown) {
                Some(need) => format!("needs {need} · {detail}"),
                None => detail.to_owned(),
            };
            let insert = if o.ends_with('=') {
                o.to_owned()
            } else {
                format!("{o} ")
            };
            Suggestion {
                label: o.to_owned(),
                insert,
                detail,
            }
        })
        .collect();
    done(items)
}

/// What a file suggestion says: "file", or for a pattern "every matching file".
fn file_detail(f: &str) -> String {
    if f.contains(['*', '?']) {
        "every matching file in that folder".into()
    } else {
        "file".into()
    }
}

fn split_list<'a>(input: &'a str, cursor: usize, part_starts: &[usize]) -> (&'a str, String) {
    let first = part_starts.first().copied().unwrap_or(cursor);
    let last = part_starts
        .iter()
        .copied()
        .rfind(|&s| s <= cursor)
        .unwrap_or(first);
    let item = input[last..cursor]
        .chars()
        .filter(|c| *c != '"' && *c != '\'')
        .collect();
    (&input[first..last], item)
}

/// Quote names containing spaces, commas or quotes so the parser reads them as one word.
pub fn quote_if_needed(s: &str) -> String {
    if s.is_empty()
        || s.chars()
            .any(|c| c.is_whitespace() || ",\"';=()`".contains(c))
    {
        format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
    } else {
        s.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake;
    impl Source for Fake {
        fn files(&mut self, query: &str, _limit: usize) -> Vec<String> {
            filter(&["simple.csv", "lab/run 3.csv"], query)
                .into_iter()
                .map(String::from)
                .collect()
        }
        fn columns(&mut self, file: &str, read: &ReadOptions) -> Option<Vec<(String, String)>> {
            if read.skip == 2 {
                return Some(vec![("after skip".into(), "numbers".into())]);
            }
            (file == "simple.csv").then(|| {
                vec![
                    ("time".into(), "numbers".into()),
                    ("temp".into(), "numbers".into()),
                    ("Voltage (V)".into(), "numbers".into()),
                    ("site".into(), "text".into()),
                ]
            })
        }
    }

    #[test]
    fn colour_lists_complete_the_last_entry() {
        let c = complete("line simple.csv y=temp,time color=orange,bl", 43, &mut Fake);
        let blue = c
            .items
            .iter()
            .find(|s| s.label == "blue")
            .expect("blue offered");
        assert_eq!(blue.insert, "color=orange,blue ");
    }

    #[test]
    fn suggests_only_options_of_the_plot_type() {
        let hist = labels("hist simple.csv x=temp ");
        assert!(hist.contains(&"bins=".to_owned()) && hist.contains(&"density".to_owned()));
        assert!(!hist.contains(&"marker=".to_owned()) && !hist.contains(&"cmap=".to_owned()));
        let line = labels("line simple.csv x=time y=temp ");
        assert!(line.contains(&"marker=".to_owned()) && line.contains(&"fit=".to_owned()));
        assert!(!line.contains(&"bins=".to_owned()) && !line.contains(&"levels=".to_owned()));
        let overlay = labels("hist simple.csv x=temp + simple.csv x=time ");
        assert!(overlay.contains(&"bins=".to_owned()));
        let next = labels("hist simple.csv x=temp ; contour simple.csv x=time y=temp ");
        assert!(next.contains(&"levels=".to_owned()) && !next.contains(&"bins=".to_owned()));
        assert!(hist.contains(&"title=".to_owned()) && hist.contains(&"--size=".to_owned()));
    }

    #[test]
    fn round_12_values_and_names() {
        let c = complete("line simple.csv y=temp cross=", 29, &mut Fake);
        assert_eq!(c.items[0].label, "curves");
        assert!(c.items[0].detail.contains("cross=50"));
        assert!(labels("line simple.csv y=temp cro").contains(&"cross=".to_owned()));
        assert!(labels("line simple.csv y=temp summ").contains(&"summary".to_owned()));
        assert!(!labels("line simple.csv y=temp sta").contains(&"stats".to_owned()));
        let p = labels("line simple.csv x=time y=temp,\"Voltage (V)\" peaks=");
        assert_eq!(p, vec!["temp".to_owned(), "Voltage (V)".to_owned()]);
        assert_eq!(
            apply("line simple.csv y=temp peaks=te", "temp"),
            "line simple.csv y=temp peaks=temp "
        );
        assert_eq!(
            labels("kde simple.csv x=temp err="),
            vec!["err= isn't used by kde".to_owned()]
        );
        assert_eq!(
            apply("kde simple.csv x=temp err=", "err= isn't used by kde"),
            "kde simple.csv x=temp err="
        );
        let f = complete(
            "scatter simple.csv x=time y=temp fit=linear fitnames=",
            54,
            &mut Fake,
        );
        assert_eq!(
            f.items.iter().map(|s| s.label.as_str()).collect::<Vec<_>>(),
            ["columns", "labels"]
        );
    }

    #[test]
    fn clashing_options_are_not_offered() {
        assert!(!labels("line simple.csv y=temp markers mark").contains(&"marker=".to_owned()));
        assert!(!labels("line simple.csv y=temp marker=o mark").contains(&"markers".to_owned()));
        assert!(!labels("line simple.csv y=temp --legend=top leg").contains(&"legend=".to_owned()));
        assert!(labels("line simple.csv y=temp mark").contains(&"markers".to_owned()));
    }

    fn labels(input: &str) -> Vec<String> {
        complete(input, input.len(), &mut Fake)
            .items
            .into_iter()
            .map(|s| s.label)
            .collect()
    }

    fn apply(input: &str, pick: &str) -> String {
        let c = complete(input, input.len(), &mut Fake);
        let s = c.items.iter().find(|s| s.label == pick).expect(pick);
        format!("{}{}{}", &input[..c.start], s.insert, &input[c.end..])
    }

    #[test]
    fn first_word_is_a_type() {
        assert_eq!(&labels("")[..3], ["line", "scatter", "bar"]);
        assert!(labels("").contains(&"hist".to_owned()));
        assert_eq!(apply("sc", "scatter"), "scatter ");
    }

    #[test]
    fn then_a_file() {
        assert_eq!(labels("line "), ["simple.csv", "lab/run 3.csv"]);
        assert_eq!(
            apply("line run", "lab/run 3.csv"),
            "line \"lab/run 3.csv\" "
        );
    }

    #[test]
    fn columns_inside_x_and_y() {
        assert_eq!(
            apply("line simple.csv x=ti", "time"),
            "line simple.csv x=time "
        );
        assert_eq!(
            apply("line simple.csv x=time y=temp,Vo", "Voltage (V)"),
            "line simple.csv x=time y=temp,\"Voltage (V)\""
        );
        assert_eq!(
            apply("line simple.csv x=time,", "temp"),
            "line simple.csv x=time,temp"
        );
        assert!(labels("line simple.csv x=time y=temp,").contains(&"time".to_owned()));
        assert_eq!(
            apply("line simple.csv x=time y=\"Voltage (V)\",te", "temp"),
            "line simple.csv x=time y=\"Voltage (V)\",temp"
        );
        assert_eq!(
            apply("line simple.csv x=time y=\"Voltage (V)\",\"te", "temp"),
            "line simple.csv x=time y=\"Voltage (V)\",temp"
        );
        assert_eq!(
            apply("line simple.csv y=temp,\"Voltage (V)\",Vo", "Voltage (V)"),
            "line simple.csv y=temp,\"Voltage (V)\",\"Voltage (V)\""
        );
        let input = "line simple.csv y= skiplines=2";
        let c = complete(input, 18, &mut Fake);
        assert_eq!(c.items[0].label, "after skip");
    }

    #[test]
    fn words_follow_the_parser() {
        assert_eq!(
            apply("line simple.csv x=time y=\"Volt", "Voltage (V)"),
            "line simple.csv x=time y=\"Voltage (V)\""
        );
        assert_eq!(
            apply("line simple.csv x=time y=smooth(temp,5),ti", "time"),
            "line simple.csv x=time y=smooth(temp,5),time"
        );
    }

    #[test]
    fn round_8_options_are_suggested() {
        assert!(labels("scatter simple.csv x=time y=temp ybr").contains(&"ybreak=".to_owned()));
        assert!(labels("line simple.csv x=time y=temp crossl").contains(&"crosslabel=".to_owned()));
        assert!(labels("line simple.csv x=time y=temp --leg").contains(&"--legend=".to_owned()));
        assert!(labels("line simple.csv x=time y=temp --wid").contains(&"--widths=".to_owned()));
        assert!(labels("scatter simple.csv x=time y=temp c").contains(&"c=".to_owned()));
        assert_eq!(
            labels("line simple.csv x=time y=temp norm="),
            ["max", "first", "area", "range"]
        );
        let c = labels("scatter simple.csv x=time y=temp c=");
        assert!(c.contains(&"temp".to_owned()) && !c.contains(&"site".to_owned()));
    }

    #[test]
    fn err_suggests_spreads_with_stat_and_number_columns() {
        let with = labels("bar simple.csv x=site y=temp stat=mean err=");
        assert_eq!(&with[..4], ["sd", "sem", "ci95", "iqr"]);
        assert!(with.contains(&"temp".to_owned()) && !with.contains(&"site".to_owned()));
        assert_eq!(
            apply("bar simple.csv x=site y=temp stat=mean err=se", "sem"),
            "bar simple.csv x=site y=temp stat=mean err=sem "
        );
        let without = labels("line simple.csv x=time y=temp err=");
        assert!(!without.contains(&"sd".to_owned()) && !without.contains(&"site".to_owned()));
    }

    #[test]
    fn options_that_need_another_say_so() {
        let detail = |text: &str, option: &str| {
            complete(text, text.len(), &mut Fake)
                .items
                .into_iter()
                .find(|s| s.label == option)
                .map(|s| s.detail)
                .unwrap()
        };
        assert!(detail("scatter simple.csv fitr", "fitrange=").starts_with("needs fit= · "));
        assert!(!detail("scatter simple.csv fit=linear fitr", "fitrange=").contains("needs"));
        assert!(
            detail(
                "scatter simple.csv fit=linear ; scatter simple.csv fitb",
                "fitband"
            )
            .starts_with("needs fit=")
        );
        assert!(detail("line simple.csv y2l", "y2label=").starts_with("needs axis=right"));
        assert!(!detail("line simple.csv axis=right y2l", "y2label=").contains("needs"));
        assert!(detail("line simple.csv showb", "showbaseline").starts_with("needs baseline="));
    }

    #[test]
    fn options_and_values() {
        assert!(labels("line simple.csv ti").contains(&"title=".to_owned()));
        assert_eq!(
            apply("line simple.csv legend=b", "br"),
            "line simple.csv legend=br "
        );
        assert_eq!(labels("line simple.csv --format="), ["png", "pdf", "svg"]);
        let c = complete("line simple.csv color=bl", 24, &mut Fake);
        assert_eq!(c.items[0].detail, "#1f77b4");
        assert!(labels("line simple.csv lo").contains(&"logy".to_owned()));
        assert_eq!(
            apply("line simple.csv --font=lat", "Latin Modern"),
            "line simple.csv --font=\"Latin Modern\" "
        );
        assert!(labels("line simple.csv --theme=").contains(&"dark".to_owned()));
    }

    #[test]
    fn new_options_panels_and_again() {
        assert!(labels("line simple.csv fi").contains(&"fit=".to_owned()));
        assert!(labels("line simple.csv fit=").contains(&"poly2".to_owned()));
        assert!(labels("line simple.csv x=time ; ").contains(&"hist".to_owned()));
        assert_eq!(
            apply("line simple.csv x=time err=te", "temp"),
            "line simple.csv x=time err=temp"
        );
        assert_eq!(
            apply("line simple.csv x=time y=temp", "temp, …"),
            "line simple.csv x=time y=temp,"
        );
        assert!(labels("ag").contains(&"again".to_owned()));
    }

    #[test]
    fn after_plus_types_and_files() {
        let l = labels("line simple.csv + ");
        assert_eq!(&l[..3], ["line", "scatter", "bar"]);
        assert!(l.contains(&"simple.csv".to_owned()));
        assert!(labels("line simple.csv x=time y=temp + y=").contains(&"temp".to_owned()));
    }

    #[test]
    fn cursor_in_the_middle_replaces_that_word() {
        let input = "line simple.csv x=t y=temp";
        let c = complete(input, 18 + 1, &mut Fake); // after "x=t"
        assert_eq!(&input[c.start..c.end], "x=t");
        assert_eq!(c.items[0].label, "time");
    }
}
