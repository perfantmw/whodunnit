//! whodunnit — before you rewrite a line, find out who wrote it and why.

mod color;
mod git;
mod report;

use std::io::IsTerminal;
use std::path::Path;
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use color::Palette;
use git::FileDiff;
use report::{render_file, render_pending, reports_to_json, HunkReport};

const VERSION: &str = env!("CARGO_PKG_VERSION");

const HELP: &str = "\
whodunnit — before you rewrite a line, find out who wrote it and why.

USAGE:
    whodunnit [REF] [OPTIONS]

ARGS:
    [REF]                  base ref to diff against (default: your pending changes)

OPTIONS:
    --base <REF>           diff this ref against the working tree / HEAD
    --staged               only look at staged changes
    -f, --file <PATH>      whole-file report: owners, bus factor, oldest lines
        --json             machine-readable output
        --min-lines <N>    ignore hunks smaller than N removed lines [default: 1]
        --color <WHEN>     auto | always | never [default: auto]
    -h, --help             print this help
    -V, --version          print version

Zero dependencies. Works offline. Nothing leaves your machine.

EXAMPLES:
    whodunnit                       archaeology on your pending changes
    whodunnit --base main           what this branch removes, relative to main
    whodunnit -f src/api.py         who owns this file, and how fragile is it
    whodunnit --json --min-lines 3  machine-readable, for CI";

struct Options {
    base: Option<String>,
    staged: bool,
    file: Option<String>,
    json: bool,
    min_lines: usize,
    color: String,
}

fn now_seconds() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn build_pending_report(
    root: &Path,
    base: Option<&str>,
    staged: bool,
    min_lines: usize,
) -> Result<Vec<HunkReport>, String> {
    let mut args: Vec<String> = vec![
        "diff".to_string(),
        "--no-color".to_string(),
        "--no-ext-diff".to_string(),
        "-U0".to_string(),
    ];
    let mut rev = "HEAD".to_string();

    if staged {
        args.push("--cached".to_string());
        if let Some(base) = base {
            rev = base.to_string();
        }
    } else if let Some(base) = base {
        args.push(base.to_string());
        rev = base.to_string();
    }
    args.push("--".to_string());

    let borrowed: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
    let diff_text = git::git(&borrowed, root)?;

    let mut reports: Vec<HunkReport> = Vec::new();
    for FileDiff {
        old_path,
        hunks,
        is_binary,
        ..
    } in git::parse_diff(&diff_text)
    {
        if is_binary {
            continue;
        }
        let Some(path) = old_path else { continue };
        for hunk in hunks {
            if hunk.old_count == 0 || hunk.old_count < min_lines {
                continue;
            }
            let lines = git::blame_range(root, &rev, &path, hunk.old_start, hunk.old_count);
            if lines.is_empty() {
                continue;
            }
            reports.push(HunkReport {
                path: path.clone(),
                hunk,
                lines,
            });
        }
    }
    Ok(reports)
}

fn parse_args(argv: Vec<String>) -> Result<Option<Options>, String> {
    let mut opts = Options {
        base: None,
        staged: false,
        file: None,
        json: false,
        min_lines: 1,
        color: "auto".to_string(),
    };
    let mut positional: Option<String> = None;
    let mut iter = argv.into_iter();

    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                println!("{HELP}");
                return Ok(None);
            }
            "-V" | "--version" => {
                println!("whodunnit {VERSION}");
                return Ok(None);
            }
            "--staged" => opts.staged = true,
            "--json" => opts.json = true,
            "--base" => {
                opts.base = Some(iter.next().ok_or("--base needs a ref")?);
            }
            "-f" | "--file" => {
                opts.file = Some(iter.next().ok_or("--file needs a path")?);
            }
            "--min-lines" => {
                let raw = iter.next().ok_or("--min-lines needs a number")?;
                opts.min_lines = raw.parse().map_err(|_| format!("bad --min-lines: {raw}"))?;
            }
            "--color" => {
                let raw = iter.next().ok_or("--color needs a value")?;
                if !matches!(raw.as_str(), "auto" | "always" | "never") {
                    return Err(format!("bad --color: {raw}"));
                }
                opts.color = raw;
            }
            other if other.starts_with('-') => return Err(format!("unknown option: {other}")),
            other => {
                if positional.is_some() {
                    return Err(format!("unexpected argument: {other}"));
                }
                positional = Some(other.to_string());
            }
        }
    }

    if opts.base.is_none() {
        opts.base = positional;
    }
    Ok(Some(opts))
}

fn run() -> Result<i32, String> {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let Some(opts) = parse_args(argv)? else {
        return Ok(0);
    };

    let root = git::repo_root()?;
    let is_tty = std::io::stdout().is_terminal();
    let c = Palette::new(color::enabled(&opts.color, is_tty));
    let now = now_seconds();

    if let Some(path) = opts.file.as_deref() {
        if opts.json {
            let entries = git::file_attributions(&root, path);
            println!(
                "{{\n  \"path\": {:?},\n  \"lines\": {}\n}}",
                path,
                entries.len()
            );
            return Ok(0);
        }
        print!("{}", render_file(&root, path, now, c, 5));
        return Ok(0);
    }

    if !git::has_commit(&root) {
        return Err("repository has no commits yet".to_string());
    }

    let reports = build_pending_report(&root, opts.base.as_deref(), opts.staged, opts.min_lines)?;
    if opts.json {
        println!("{}", reports_to_json(&reports, now));
    } else {
        print!("{}", render_pending(&reports, &root, now, c));
    }
    Ok(0)
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => ExitCode::from(code as u8),
        Err(message) => {
            let c = Palette::new(color::enabled("auto", std::io::stdout().is_terminal()));
            eprintln!("{}", c.red(&format!("whodunnit: {message}")));
            ExitCode::from(2)
        }
    }
}
