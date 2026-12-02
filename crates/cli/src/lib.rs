//! This is a library so the Mac app can run it too: EasyPlots.app links itself as
//! `/usr/local/bin/easyplots` and calls `run` when started under that name.

use std::path::PathBuf;

use easyplots_core::data::Stats;
use easyplots_core::{Config, Engine};

const HELP: &str = "\
easyplots: fast plots from CSV files

Usage:
  easyplots <command>            make a plot and save it in the output folder
  easyplots --columns <file>     list a file's columns and what they hold
  easyplots --stats <file>...    N, mean, sd, median, min and max of each number column
  easyplots --svg <command>      print the plot as SVG instead of saving it
  easyplots --time <command>     also show how long each step took
  easyplots --each \"<pattern>\" <command>   one plot per matching file: the file goes
                                 after the plot type (--each \"runs/*.csv\" line x=t y=temp)
  easyplots preset                list saved presets
  easyplots preset <name> <file>  draw a preset with another file
  easyplots again <plot> [more]  print the command a saved plot was made from; with more
                                 options after it, draw it again with those added
  easyplots --complete \"<text>\"  the launcher's suggestions for text typed so far (JSON)
  easyplots --version | --help

Examples:
  easyplots line data.csv x=time y=temp
  easyplots line data.csv x=time y=temp,pressure title=\"Run 3\"
  easyplots line a.csv x=t y=temp + b.csv x=t y=temp --out=compare.pdf
  easyplots scatter data.csv x=2 y=3 color=orange
  easyplots bar sales.csv x=month y=north,south --size=15x10cm
  easyplots hist data.csv y=temp bins=30
  easyplots scatter data.csv x=dose y=resp err=sd fit=linear
  easyplots line a.csv x=t y=temp \";\" hist a.csv y=temp   (quote the ; for the shell)

Files are looked up in the current folder, then in data_dir. Plots are saved in the
output folder. Both are set in ~/.config/easyplots/config.toml (or $EASYPLOTS_CONFIG).
The full command language is in docs/SPEC.md.";

/// Run the command with its arguments (without the program name). Returns the exit code.
pub fn run(args: &[String]) -> i32 {
    let (mode, rest) = match args.first().map(String::as_str) {
        None | Some("--help" | "-h") => {
            println!("{HELP}");
            return 0;
        }
        Some("--settings-json") => {
            let info = serde_json::json!({
                "fields": easyplots_core::settings::fields(),
                "values": easyplots_core::settings::values(&Config::default()),
                "config_path": "~/.config/easyplots/config.toml",
                "presets": [],
                "warnings": [],
                "version": easyplots_core::VERSION,
            });
            println!("{info}");
            return 0;
        }
        Some("--version" | "-V") => {
            println!("easyplots {}", easyplots_core::VERSION);
            return 0;
        }
        Some(
            m @ ("--complete" | "--columns" | "--stats" | "--svg" | "--time" | "--each" | "again"
            | "preset"),
        ) => (m, &args[1..]),
        Some(_) => ("plot", args),
    };

    let config_path = Config::default_path();
    let config = match Config::load(&config_path) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("easyplots: {e}");
            return 1;
        }
    };
    let mut engine = Engine::new(config);
    let cwd: Option<PathBuf> = std::env::current_dir().ok();
    let command = join_args(rest);

    let result = match mode {
        "--complete" => {
            let text = rest.first().cloned().unwrap_or_default();
            let mut src = CliSource(&mut engine, cwd.clone());
            let c = easyplots_core::complete::complete(&text, text.len(), &mut src);
            println!(
                "{}",
                serde_json::json!({ "start": c.start, "end": c.end, "items": c.items })
            );
            Ok(())
        }
        "--columns" => list_columns(&mut engine, &command, cwd.as_deref()),
        "--stats" => rest
            .iter()
            .try_for_each(|file| print_stats(&mut engine, file, cwd.as_deref())),
        "again" => again(&mut engine, rest, cwd.as_deref()),
        "preset" => preset(&mut engine, &config_path, rest, cwd.as_deref()),
        "--each" => each(&mut engine, rest, cwd.as_deref()),
        "--svg" => engine
            .render(&command, cwd.as_deref())
            .map(|r| print!("{}", r.svg)),
        _ => engine.plot(&command, cwd.as_deref()).map(|saved| {
            println!("{}", saved.path.display());
            for report in &saved.fit_reports {
                println!("{report}");
            }
            if engine.config.launcher.advice {
                for a in &saved.advice {
                    eprintln!("hint: {}", a.text);
                }
            }
            if mode == "--time" {
                let t = saved.timings;
                let ms = |d: std::time::Duration| d.as_secs_f64() * 1000.0;
                eprintln!(
                    "parse {:.1} ms · load {:.1} ms · draw {:.1} ms · encode {:.1} ms · write {:.1} ms · total {:.1} ms",
                    ms(t.parse),
                    ms(t.load),
                    ms(t.render),
                    ms(t.encode),
                    ms(t.write),
                    ms(t.total())
                );
            }
        }),
    };
    match result {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("easyplots: {}", e.display_with(&command));
            1
        }
    }
}

fn again(
    engine: &mut Engine,
    rest: &[String],
    cwd: Option<&std::path::Path>,
) -> Result<(), easyplots_core::Error> {
    let Some((plot, more)) = rest.split_first() else {
        return Err(easyplots_core::Error::new(
            "again needs a plot file: easyplots again ~/Plots/name.png",
        ));
    };
    let stored = engine.recall(plot, cwd)?;
    if more.is_empty() {
        println!("{stored}");
        return Ok(());
    }
    let command = easyplots_core::command::with_more(&stored, &join_args(more));
    let saved = engine
        .plot(&command, cwd)
        .map_err(|e| easyplots_core::Error::new(e.display_with(&command)))?;
    println!("{}", saved.path.display());
    Ok(())
}

fn each(
    engine: &mut Engine,
    rest: &[String],
    cwd: Option<&std::path::Path>,
) -> Result<(), easyplots_core::Error> {
    let Some((pattern, words)) = rest.split_first() else {
        return Err(easyplots_core::Error::new(
            "--each needs a pattern and a command: easyplots --each \"runs/*.csv\" line x=t y=temp",
        ));
    };
    if words.is_empty() {
        return Err(easyplots_core::Error::new(
            "--each needs the command after the pattern, without its file: \
             easyplots --each \"runs/*.csv\" line x=t y=temp",
        ));
    }
    let files = easyplots_core::figure::Lookup::new(&engine.config, cwd).matching(pattern);
    if files.is_empty() {
        return Err(easyplots_core::Error::new(format!(
            "no files match {pattern}"
        )));
    }
    let (first, options) = words.split_first().expect("checked above");
    let options = join_args(options);
    for file in files {
        let name = easyplots_core::complete::quote_if_needed(&file.display().to_string());
        let command = format!("{first} {name} {options}");
        let saved = engine
            .plot(&command, cwd)
            .map_err(|e| easyplots_core::Error::new(e.display_with(&command)))?;
        println!("{}", saved.path.display());
    }
    Ok(())
}

fn preset(
    engine: &mut Engine,
    config_path: &std::path::Path,
    rest: &[String],
    cwd: Option<&std::path::Path>,
) -> Result<(), easyplots_core::Error> {
    let (history, warning) =
        easyplots_core::history::History::load(&Config::history_path(config_path), 1);
    if let Some(w) = warning {
        eprintln!("{w}");
    }
    let Some((name, rest)) = rest.split_first() else {
        if history.presets().is_empty() {
            println!("No presets yet. Save one from the launcher's preview with ⌘D.");
        }
        for p in history.presets() {
            println!("{:<16} {}", p.name, p.command);
        }
        return Ok(());
    };
    let p = history.preset(name).ok_or_else(|| {
        easyplots_core::Error::new(format!(
            "no preset \"{name}\"{}",
            easyplots_core::error::suggestion(
                name,
                history.presets().iter().map(|p| p.name.as_str())
            )
        ))
    })?;
    let Some((file, more)) = rest.split_first() else {
        println!("{}", p.command);
        return Ok(());
    };
    let mut command = easyplots_core::history::with_file(&p.command, file)?;
    if !more.is_empty() {
        command = easyplots_core::command::with_more(&command, &join_args(more));
    }
    let saved = engine
        .plot(&command, cwd)
        .map_err(|e| easyplots_core::Error::new(e.display_with(&command)))?;
    println!("{}", saved.path.display());
    Ok(())
}

struct CliSource<'a>(&'a mut Engine, Option<PathBuf>);

impl easyplots_core::complete::Source for CliSource<'_> {
    fn files(&mut self, _query: &str, _limit: usize) -> Vec<String> {
        Vec::new()
    }
    fn columns(
        &mut self,
        file: &str,
        read: &easyplots_core::data::ReadOptions,
    ) -> Option<Vec<(String, String)>> {
        let table = self.0.columns_read(file, read, self.1.as_deref()).ok()?;
        Some(
            table
                .columns
                .iter()
                .map(|c| (c.name.clone(), c.data.kind().name().to_owned()))
                .collect(),
        )
    }
}

fn list_columns(
    engine: &mut Engine,
    file: &str,
    cwd: Option<&std::path::Path>,
) -> Result<(), easyplots_core::Error> {
    let table = engine.columns(file, cwd)?;
    println!("{} ({} rows)", table.path.display(), table.rows);
    for (i, c) in table.columns.iter().enumerate() {
        let kind = c.data.kind().name();
        println!("  {:>2}  {:<24} {kind:<8} {}", i + 1, c.name, c.summary());
    }
    Ok(())
}

fn print_stats(
    engine: &mut Engine,
    file: &str,
    cwd: Option<&std::path::Path>,
) -> Result<(), easyplots_core::Error> {
    let table = engine.columns(file, cwd)?;
    println!("{} ({} rows)", table.path.display(), table.rows);
    println!(
        "  {:<24} {:>6} {:>10} {:>10} {:>10} {:>10} {:>10}",
        "column", "N", "mean", "sd", "median", "min", "max"
    );
    for c in &table.columns {
        let easyplots_core::data::ColumnData::Number(v) = &c.data else {
            continue;
        };
        let Some(s) = Stats::of(v) else {
            continue;
        };
        let f = |v: f64| s.show(v);
        println!(
            "  {:<24} {:>6} {:>10} {:>10} {:>10} {:>10} {:>10}",
            c.name,
            s.n,
            f(s.mean),
            f(s.sd),
            f(s.median),
            f(s.min),
            f(s.max)
        );
    }
    Ok(())
}

/// Rebuild the command text from the shell's arguments. The shell has already removed
/// quotes, so values with spaces are quoted again: `title=Run 3` → `title="Run 3"`.
/// Options that take one value per column are quoted piece by piece, because the shell
/// glues `label="Run A","Run B"` into `label=Run A,Run B` (a single label with a comma
/// needs single quotes round it in Terminal: `label='"Run A, warm"'`). An argument that
/// still holds quotes was quoted on purpose and is passed on as it is.
fn join_args(args: &[String]) -> String {
    args.iter()
        .map(|a| {
            if !a.chars().any(char::is_whitespace) || a.contains('"') {
                return a.clone();
            }
            let escaped = a.replace('\\', "\\\\");
            match escaped.split_once('=') {
                Some((key, value)) if !key.contains(char::is_whitespace) => {
                    let plain = key.trim_start_matches('-');
                    let pieces = if LIST_KEYS.contains(&plain) {
                        top_level_pieces(value)
                    } else if MARK_KEYS.contains(&plain) {
                        mark_pieces(value)
                    } else {
                        vec![value]
                    };
                    let quoted: Vec<String> = pieces.iter().map(|v| format!("\"{v}\"")).collect();
                    format!("{key}={}", quoted.join(","))
                }
                _ => format!("\"{escaped}\""),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn top_level_pieces(value: &str) -> Vec<&str> {
    let (mut depth, mut start, mut out) = (0i32, 0, Vec::new());
    for (i, c) in value.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => {
                out.push(&value[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(&value[start..]);
    out
}

/// A label may hold commas too, so only a comma with a new position after it starts the
/// next mark.
fn mark_pieces(value: &str) -> Vec<&str> {
    let (mut start, mut out) = (0, Vec::new());
    for (i, _) in value.match_indices(',') {
        let (before, after) = (&value[..i], &value[i + 1..]);
        let end = after.find([':', ',']).unwrap_or(after.len());
        let position = &after[..end];
        let thousands = before.ends_with(|c: char| c.is_ascii_digit())
            && position.len() == 3
            && !after[end..].starts_with(':');
        if !thousands && position.parse::<f64>().is_ok_and(f64::is_finite) {
            out.push(&value[start..i]);
            start = i + 1;
        }
    }
    out.push(&value[start..]);
    out
}

const MARK_KEYS: &[&str] = &[
    "hline", "vline", "hline2", "vline2", "span", "yspan", "yspan2",
];

/// Differs from what core reads as lists: there `xerr=` is one column, and `groups=` and
/// `highlight=` are lists too (core finds their names when quoted as one).
const LIST_KEYS: &[&str] = &[
    "x", "y", "label", "color", "colour", "marker", "style", "dash", "err", "yerr", "xerr", "axis",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requotes_values_with_spaces() {
        let args: Vec<String> = ["line", "my data.csv", "title=Run 3", "y=a,b"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(
            join_args(&args),
            r#"line "my data.csv" title="Run 3" y=a,b"#
        );
    }

    #[test]
    fn labelled_marks_stay_apart() {
        let joined = |arg: &str| join_args(&[arg.to_owned()]);
        assert_eq!(
            joined("hline=3:top line,4:mid line"),
            r#"hline="3:top line","4:mid line""#
        );
        assert_eq!(joined("vline=3:top line,4"), r#"vline="3:top line","4""#);
        assert_eq!(
            joined("span=1:2:warm up,-3:4:cool down"),
            r#"span="1:2:warm up","-3:4:cool down""#
        );
        assert_eq!(joined("hline=3:hot, dry"), r#"hline="3:hot, dry""#);
        assert_eq!(joined("hline=3:hot,dry day"), r#"hline="3:hot,dry day""#);
        assert_eq!(
            joined("hline=3:limit of 1,000"),
            r#"hline="3:limit of 1,000""#
        );
        assert_eq!(joined("hline=3:cold run"), r#"hline="3:cold run""#);
    }

    #[test]
    fn list_values_stay_lists() {
        let args: Vec<String> = ["line", "f.csv", "label=Weight (%),Impact (%)", "y=T (C),p"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(
            join_args(&args),
            r#"line f.csv label="Weight (%)","Impact (%)" y="T (C)","p""#
        );
        let args = vec!["y=smooth(a, 9),b c".to_string()];
        assert_eq!(join_args(&args), r#"y="smooth(a, 9)","b c""#);
        let args = vec![r#"label="Run A, warm""#.to_string()];
        assert_eq!(join_args(&args), r#"label="Run A, warm""#);
    }
}
