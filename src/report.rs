//! Turning blame data into something a human can act on.

use crate::color::Palette;
use crate::git::{file_commit_count, Attribution, Hunk};

pub struct HunkReport {
    pub path: String,
    pub hunk: Hunk,
    pub lines: Vec<Attribution>,
}

impl HunkReport {
    pub fn commits(&self) -> Vec<&Attribution> {
        let mut out: Vec<&Attribution> = Vec::new();
        for line in &self.lines {
            if !out.iter().any(|c| c.sha == line.sha) {
                out.push(line);
            }
        }
        out
    }

    pub fn authors(&self) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        for line in &self.lines {
            if !out.iter().any(|a| *a == line.author) {
                out.push(&line.author);
            }
        }
        out
    }

    pub fn oldest(&self) -> Option<&Attribution> {
        self.lines.iter().min_by_key(|a| a.timestamp)
    }

    pub fn newest(&self) -> Option<&Attribution> {
        self.lines.iter().max_by_key(|a| a.timestamp)
    }
}

pub fn human_age(seconds: i64) -> String {
    let seconds = seconds.max(0);
    let day = 86_400;
    if seconds < day {
        return "today".to_string();
    }
    if seconds < day * 30 {
        return format!("{}d ago", seconds / day);
    }
    if seconds < day * 365 {
        return format!("{}mo ago", seconds / (day * 30));
    }
    let years = seconds as f64 / (day as f64 * 365.0);
    if years < 2.0 {
        return "1y ago".to_string();
    }
    format!("{}y ago", years as i64)
}

pub fn truncate(text: &str, width: usize) -> String {
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.chars().count() <= width {
        return collapsed;
    }
    let mut out: String = collapsed.chars().take(width.saturating_sub(1)).collect();
    out.push('\u{2026}');
    out
}

/// (label, explanation)
pub fn risk_tag(count: usize, authors: usize, oldest_seconds: i64) -> (&'static str, String) {
    let years = oldest_seconds as f64 / (86_400.0 * 365.0);
    if authors >= 3 && count >= 10 {
        return (
            "high blast radius",
            format!("{count} lines, {authors} owners"),
        );
    }
    if years >= 3.0 && authors >= 2 {
        return (
            "load-bearing",
            format!("{count} lines untouched for {years:.0}y"),
        );
    }
    if years >= 2.0 {
        return ("load-bearing", format!("oldest line is {years:.0}y old"));
    }
    if authors >= 2 {
        return ("shared code", format!("{authors} owners, {count} lines"));
    }
    if count >= 40 {
        return ("big delete", format!("{count} lines in one hunk"));
    }
    ("low risk", "single recent owner".to_string())
}

fn plural<'a>(n: usize, one: &'a str, many: &'a str) -> &'a str {
    if n == 1 {
        one
    } else {
        many
    }
}

// --------------------------------------------------------------------- pending

pub fn render_pending(
    reports: &[HunkReport],
    root: &std::path::Path,
    now: i64,
    c: Palette,
) -> String {
    if reports.is_empty() {
        return format!(
            "{}\n",
            c.green("  Nothing to dig into — no removed lines in this diff.")
        );
    }

    let total_lines: usize = reports.iter().map(|r| r.lines.len()).sum();
    let mut files: Vec<&str> = Vec::new();
    for report in reports {
        if !files.contains(&report.path.as_str()) {
            files.push(&report.path);
        }
    }

    let mut out: Vec<String> = Vec::new();
    out.push(c.bold(&format!(
        "  {} {} · {} {} · {} {} about to be rewritten",
        reports.len(),
        plural(reports.len(), "hunk", "hunks"),
        files.len(),
        plural(files.len(), "file", "files"),
        total_lines,
        plural(total_lines, "line", "lines"),
    )));
    out.push(String::new());

    for path in files {
        let file_reports: Vec<&HunkReport> = reports.iter().filter(|r| r.path == path).collect();
        out.push(c.bold(&c.cyan(&format!("  {path}"))));
        out.push(c.dim(&format!(
            "    {} commits have touched this file",
            file_commit_count(root, "HEAD", path)
        )));

        let mut sorted = file_reports.clone();
        sorted.sort_by_key(|r| r.hunk.old_start);

        for report in sorted {
            let h = &report.hunk;
            let (Some(oldest), Some(newest)) = (report.oldest(), report.newest()) else {
                continue;
            };
            let authors = report.authors();
            let (label, why) = risk_tag(report.lines.len(), authors.len(), now - oldest.timestamp);
            let rewritten = report.lines.len();

            out.push(String::new());
            out.push(format!(
                "    {} -{},{} {} +{},{}   {}",
                c.dim("@@"),
                h.old_start,
                h.old_count,
                c.dim("→"),
                h.new_start,
                h.new_count,
                c.dim(&format!(
                    "{rewritten} {} rewritten",
                    plural(rewritten, "old line", "old lines")
                )),
            ));

            for (offset, removed) in h.removed.iter().take(3).enumerate() {
                let number = c.dim(&format!("{:>5}", h.old_start + offset));
                let trimmed = removed.trim_end();
                let body = if trimmed.is_empty() {
                    "(blank line)".to_string()
                } else {
                    truncate(trimmed, 62)
                };
                out.push(format!("    {number} {} {body}", c.red("-")));
            }
            if h.removed.len() > 3 {
                let rest = h.removed.len() - 3;
                out.push(c.dim(&format!(
                    "          - … {rest} more {}",
                    plural(rest, "line", "lines")
                )));
            }

            out.push(format!(
                "    {}  {:<18}  {:<9}  {}",
                c.dim("oldest"),
                c.bold(&truncate(&oldest.author, 18)),
                c.green(&human_age(now - oldest.timestamp)),
                c.dim(&truncate(&oldest.summary, 48)),
            ));
            if newest.sha != oldest.sha {
                out.push(format!(
                    "    {}  {:<18}  {:<9}  {}",
                    c.dim("newest"),
                    c.bold(&truncate(&newest.author, 18)),
                    c.green(&human_age(now - newest.timestamp)),
                    c.dim(&truncate(&newest.summary, 48)),
                ));
            }

            let owners = authors.join(", ");
            let commit_count = report.commits().len();
            out.push(format!(
                "    {}  {}  {}",
                c.dim("owners"),
                truncate(&owners, 44),
                c.dim(&format!(
                    "· {commit_count} {}",
                    plural(commit_count, "commit", "commits")
                )),
            ));

            let hot = matches!(label, "high blast radius" | "load-bearing");
            let marker = if hot { c.red("!") } else { c.yellow("~") };
            let name = if hot {
                c.bold(label)
            } else {
                label.to_string()
            };
            out.push(format!(
                "    {}    {marker} {name} {}",
                c.dim("risk"),
                c.dim(&format!("— {why}"))
            ));
            out.push(c.dim(&format!(
                "    dig     git log -L {},{}:{}",
                h.old_start,
                h.old_start + h.old_count - 1,
                path
            )));
        }
        out.push(String::new());
    }

    out.push(c.dim("  Tip: `git log -L` shows the full life story of those exact lines."));
    out.join("\n") + "\n"
}

// --------------------------------------------------------------------- file mode

pub fn render_file(root: &std::path::Path, path: &str, now: i64, c: Palette, top: usize) -> String {
    let entries = crate::git::file_attributions(root, path);
    if entries.is_empty() {
        return format!(
            "{}\n",
            c.yellow(&format!(
                "  Could not blame {path} — does it exist in HEAD?"
            ))
        );
    }

    let total = entries.len();

    // author -> line count, first-seen order
    let mut ranked: Vec<(String, usize)> = Vec::new();
    for entry in &entries {
        match ranked.iter_mut().find(|(name, _)| *name == entry.author) {
            Some((_, count)) => *count += 1,
            None => ranked.push((entry.author.clone(), 1)),
        }
    }
    ranked.sort_by_key(|a| std::cmp::Reverse(a.1));

    // bus factor: fewest authors owning more than half the file
    let mut covered = 0;
    let mut bus = 0;
    for (_, count) in &ranked {
        covered += count;
        bus += 1;
        if covered * 2 > total {
            break;
        }
    }

    let mut out: Vec<String> = Vec::new();
    out.push(c.bold(&c.cyan(&format!("  {path}"))));
    out.push(c.dim(&format!(
        "    {total} lines · {} authors · {} commits",
        ranked.len(),
        file_commit_count(root, "HEAD", path)
    )));
    out.push(String::new());

    let bus_names = ranked
        .iter()
        .take(bus)
        .map(|(n, _)| n.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    out.push(format!(
        "    {} {} {}",
        c.dim("bus factor"),
        c.red(&bus.to_string()),
        c.dim(&format!("— {bus_names} hold the majority"))
    ));
    out.push(String::new());
    out.push(format!("    {}", c.dim("owners")));

    let width = ranked
        .iter()
        .map(|(n, _)| n.chars().count())
        .max()
        .unwrap_or(10);
    for (name, count) in ranked.iter().take(8) {
        let share = *count as f64 / total as f64;
        let bar = "#".repeat(((share * 30.0).round() as usize).max(1));
        out.push(format!(
            "      {:<width$}  {} {}",
            name,
            c.blue(&bar),
            c.dim(&format!("{count} lines · {:.0}%", share * 100.0)),
            width = width
        ));
    }

    out.push(String::new());
    out.push(format!("    {}", c.dim("oldest surviving lines")));
    let mut oldest: Vec<&Attribution> = entries.iter().collect();
    oldest.sort_by_key(|e| e.timestamp);
    let mut seen: Vec<&str> = Vec::new();
    for entry in oldest {
        if seen.contains(&entry.sha.as_str()) {
            continue;
        }
        seen.push(&entry.sha);
        if seen.len() > top {
            break;
        }
        out.push(format!(
            "      {:<9} {:<16} {}",
            c.green(&human_age(now - entry.timestamp)),
            c.bold(&truncate(&entry.author, 16)),
            c.dim(&truncate(&entry.summary, 44)),
        ));
    }

    out.push(String::new());
    out.join("\n") + "\n"
}

// --------------------------------------------------------------------- json

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

fn json_string(text: &str) -> String {
    format!("\"{}\"", escape(text))
}

fn json_string_array(items: &[&str]) -> String {
    let inner: Vec<String> = items.iter().map(|i| json_string(i)).collect();
    format!("[{}]", inner.join(", "))
}

pub fn reports_to_json(reports: &[HunkReport], now: i64) -> String {
    let mut hunks: Vec<String> = Vec::new();
    for report in reports {
        let (Some(oldest), Some(newest)) = (report.oldest(), report.newest()) else {
            continue;
        };
        let authors = report.authors();
        let (label, _) = risk_tag(report.lines.len(), authors.len(), now - oldest.timestamp);
        hunks.push(format!(
            "    {{\n      \"path\": {},\n      \"hunk\": {{\n        \"old_start\": {},\n        \"old_count\": {},\n        \"new_start\": {},\n        \"new_count\": {}\n      }},\n      \"lines\": {},\n      \"authors\": {},\n      \"commits\": {},\n      \"oldest\": {{\n        \"author\": {},\n        \"age_seconds\": {},\n        \"summary\": {},\n        \"sha\": {}\n      }},\n      \"newest\": {{\n        \"author\": {},\n        \"age_seconds\": {},\n        \"summary\": {},\n        \"sha\": {}\n      }},\n      \"risk\": {}\n    }}",
            json_string(&report.path),
            report.hunk.old_start,
            report.hunk.old_count,
            report.hunk.new_start,
            report.hunk.new_count,
            report.lines.len(),
            json_string_array(&authors),
            report.commits().len(),
            json_string(&oldest.author),
            now - oldest.timestamp,
            json_string(&oldest.summary),
            json_string(&oldest.sha),
            json_string(&newest.author),
            now - newest.timestamp,
            json_string(&newest.summary),
            json_string(&newest.sha),
            json_string(label),
        ));
    }

    format!(
        "{{\n  \"version\": \"{}\",\n  \"hunks\": [\n{}\n  ]\n}}",
        env!("CARGO_PKG_VERSION"),
        hunks.join(",\n")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const YEAR: i64 = 86_400 * 365;

    #[test]
    fn ages_read_like_a_human_wrote_them() {
        assert_eq!(human_age(60), "today");
        assert_eq!(human_age(86_400 * 3), "3d ago");
        assert_eq!(human_age(86_400 * 45), "1mo ago");
        assert_eq!(human_age(86_400 * 800), "2y ago");
        assert_eq!(human_age(-5), "today");
    }

    #[test]
    fn truncate_is_character_safe() {
        assert_eq!(truncate("short", 40), "short");
        assert_eq!(truncate(&"x".repeat(100), 20).chars().count(), 20);
        // multibyte input must not panic on a byte boundary
        assert_eq!(truncate("中文测试中文测试", 5).chars().count(), 5);
    }

    #[test]
    fn truncate_collapses_whitespace() {
        assert_eq!(truncate("a   b\n c", 40), "a b c");
    }

    #[test]
    fn risk_escalates_with_ownership_and_age() {
        assert_eq!(risk_tag(4, 1, YEAR / 10).0, "low risk");
        assert_eq!(risk_tag(12, 3, YEAR * 4).0, "high blast radius");
        assert_eq!(risk_tag(4, 2, YEAR * 3).0, "load-bearing");
        assert_eq!(risk_tag(4, 2, YEAR / 2).0, "shared code");
        assert_eq!(risk_tag(50, 1, YEAR / 10).0, "big delete");
    }

    #[test]
    fn json_escapes_the_awkward_characters() {
        assert_eq!(json_string(r#"a "b" \c"#), r#""a \"b\" \\c""#);
        assert_eq!(json_string("line\nbreak"), "\"line\\nbreak\"");
    }
}
