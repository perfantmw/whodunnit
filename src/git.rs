//! Thin wrapper over the `git` binary plus the two parsers that matter:
//! unified diff (`-U0`) and blame porcelain.

use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone)]
pub struct Attribution {
    pub sha: String,
    pub author: String,
    pub email: String,
    pub timestamp: i64,
    pub summary: String,
}

#[derive(Debug, Clone, Default)]
pub struct Hunk {
    pub old_start: usize,
    pub old_count: usize,
    pub new_start: usize,
    pub new_count: usize,
    pub removed: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct FileDiff {
    pub old_path: Option<String>,
    pub new_path: Option<String>,
    pub hunks: Vec<Hunk>,
    pub is_binary: bool,
}

pub fn git(args: &[&str], cwd: &Path) -> Result<String, String> {
    let output = Command::new("git")
        .arg("--no-pager")
        .args(args)
        .current_dir(cwd)
        .output()
        .map_err(|e| format!("cannot run git: {e}"))?;

    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    if output.status.success() {
        return Ok(stdout);
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    let message = stderr.trim();
    Err(if message.is_empty() {
        format!("git {} failed", args.join(" "))
    } else {
        message.to_string()
    })
}

/// Same call, but a non-zero exit is not an error (blame on odd paths, mostly).
fn git_lossy(args: &[&str], cwd: &Path) -> String {
    Command::new("git")
        .arg("--no-pager")
        .args(args)
        .current_dir(cwd)
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default()
}

pub fn repo_root() -> Result<PathBuf, String> {
    let out = git(&["rev-parse", "--show-toplevel"], Path::new("."))
        .map_err(|_| "not inside a git repository".to_string())?;
    let trimmed = out.trim();
    if trimmed.is_empty() {
        return Err("not inside a git repository".to_string());
    }
    Ok(PathBuf::from(trimmed))
}

pub fn has_commit(root: &Path) -> bool {
    git(&["rev-parse", "--verify", "HEAD"], root).is_ok()
}

pub fn file_commit_count(root: &Path, rev: &str, path: &str) -> usize {
    git_lossy(&["rev-list", "--count", rev, "--", path], root)
        .trim()
        .parse()
        .unwrap_or(0)
}

// --------------------------------------------------------------------- paths

fn clean_path(raw: &str) -> String {
    let mut path = raw.split('\t').next().unwrap_or("").trim().to_string();
    if path.len() > 1 && path.starts_with('"') && path.ends_with('"') {
        path = path[1..path.len() - 1]
            .replace("\\\"", "\"")
            .replace("\\\\", "\\");
    }
    if let Some(rest) = path.strip_prefix("a/").or_else(|| path.strip_prefix("b/")) {
        path = rest.to_string();
    }
    path
}

// --------------------------------------------------------------------- diff

pub fn parse_diff(text: &str) -> Vec<FileDiff> {
    let mut files: Vec<FileDiff> = Vec::new();

    for line in text.lines() {
        if line.starts_with("diff --git ") {
            files.push(FileDiff::default());
            continue;
        }
        let Some(current) = files.last_mut() else {
            continue;
        };

        if let Some(raw) = line.strip_prefix("--- ") {
            let raw = raw.trim();
            current.old_path = if raw == "/dev/null" {
                None
            } else {
                Some(clean_path(raw))
            };
        } else if let Some(raw) = line.strip_prefix("+++ ") {
            let raw = raw.trim();
            current.new_path = if raw == "/dev/null" {
                None
            } else {
                Some(clean_path(raw))
            };
        } else if line.starts_with("Binary files ") || line.starts_with("GIT binary patch") {
            current.is_binary = true;
        } else if line.starts_with("@@ ") {
            if let Some(hunk) = parse_hunk_header(line) {
                current.hunks.push(hunk);
            }
        } else if let Some(body) = line.strip_prefix('-') {
            if let Some(hunk) = current.hunks.last_mut() {
                hunk.removed.push(body.to_string());
            }
        }
    }

    files
}

fn parse_hunk_header(line: &str) -> Option<Hunk> {
    let rest = line.strip_prefix("@@ -")?;
    let (numbers, _) = rest.split_once(" @@")?;
    let mut parts = numbers.split(' ');

    let (old_start, old_count) = parse_range(parts.next()?)?;
    let new_part = parts.next()?.strip_prefix('+')?;
    let (new_start, new_count) = parse_range(new_part)?;

    Some(Hunk {
        old_start,
        old_count,
        new_start,
        new_count,
        removed: Vec::new(),
    })
}

fn parse_range(text: &str) -> Option<(usize, usize)> {
    match text.split_once(',') {
        Some((start, count)) => Some((start.parse().ok()?, count.parse().ok()?)),
        None => Some((text.parse().ok()?, 1)),
    }
}

// --------------------------------------------------------------------- blame

fn is_sha(raw: &str) -> bool {
    raw.len() >= 7 && raw.chars().all(|c| c.is_ascii_hexdigit() || c == '^')
}

pub fn parse_blame(out: &str) -> Vec<Attribution> {
    let mut entries: Vec<Attribution> = Vec::new();
    let mut current: Option<Attribution> = None;
    // One shared struct per commit, so author/summary are parsed once.
    let mut cache: Vec<Attribution> = Vec::new();

    for line in out.lines() {
        if line.starts_with('\t') {
            if let Some(entry) = current.clone() {
                let shared = match cache.iter().find(|a| a.sha == entry.sha) {
                    Some(found) => found.clone(),
                    None => {
                        cache.push(entry.clone());
                        entry
                    }
                };
                entries.push(shared);
            }
            continue;
        }
        if line.trim().is_empty() {
            continue;
        }

        let mut parts = line.split(' ');
        if let (Some(first), Some(_), Some(_)) = (parts.next(), parts.next(), parts.next()) {
            if is_sha(first) {
                current = Some(Attribution {
                    sha: first.trim_start_matches('^').to_string(),
                    author: "unknown".to_string(),
                    email: String::new(),
                    timestamp: 0,
                    summary: String::new(),
                });
                continue;
            }
        }

        let Some(entry) = current.as_mut() else {
            continue;
        };
        if let Some(v) = line.strip_prefix("author ") {
            entry.author = v.to_string();
        } else if let Some(v) = line.strip_prefix("author-mail ") {
            entry.email = v.trim_matches(|c| c == '<' || c == '>').to_string();
        } else if let Some(v) = line.strip_prefix("author-time ") {
            entry.timestamp = v.trim().parse().unwrap_or(0);
        } else if let Some(v) = line.strip_prefix("summary ") {
            entry.summary = v.to_string();
        }
    }

    entries
}

pub fn blame_range(
    root: &Path,
    rev: &str,
    path: &str,
    start: usize,
    count: usize,
) -> Vec<Attribution> {
    let range = format!("{start},{}", start + count - 1);
    let out = git_lossy(
        &["blame", "--porcelain", "-L", &range, rev, "--", path],
        root,
    );
    parse_blame(&out)
}

pub fn file_attributions(root: &Path, path: &str) -> Vec<Attribution> {
    let out = git_lossy(&["blame", "--porcelain", "HEAD", "--", path], root);
    parse_blame(&out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHA: &str = "a1b2c3d4e5f60718293a4b5c6d7e8f9012345678";

    #[test]
    fn parses_a_hunk_with_removed_lines() {
        let diff = "\
diff --git a/src/auth.py b/src/auth.py
--- a/src/auth.py
+++ b/src/auth.py
@@ -5,4 +5,3 @@
-    with lock:
-        return \"x\"
";
        let files = parse_diff(diff);
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].old_path.as_deref(), Some("src/auth.py"));
        assert_eq!(files[0].hunks.len(), 1);
        let hunk = &files[0].hunks[0];
        assert_eq!(
            (
                hunk.old_start,
                hunk.old_count,
                hunk.new_start,
                hunk.new_count
            ),
            (5, 4, 5, 3)
        );
        assert_eq!(hunk.removed, vec!["    with lock:", "        return \"x\""]);
    }

    #[test]
    fn hunk_header_without_counts_defaults_to_one() {
        let hunk = parse_hunk_header("@@ -7 +9,2 @@ context").expect("header");
        assert_eq!((hunk.old_start, hunk.old_count), (7, 1));
        assert_eq!((hunk.new_start, hunk.new_count), (9, 2));
    }

    #[test]
    fn newly_added_file_keeps_no_old_path() {
        let diff = "\
diff --git a/new.py b/new.py
--- /dev/null
+++ b/new.py
@@ -0,0 +1,2 @@
+hello
";
        let files = parse_diff(diff);
        assert_eq!(files[0].old_path, None);
        assert_eq!(files[0].new_path.as_deref(), Some("new.py"));
    }

    #[test]
    fn binary_files_are_flagged() {
        let diff = "\
diff --git a/logo.png b/logo.png
Binary files a/logo.png and b/logo.png differ
";
        assert!(parse_diff(diff)[0].is_binary);
    }

    #[test]
    fn paths_lose_their_prefix_and_quotes() {
        assert_eq!(clean_path("a/src/auth.py"), "src/auth.py");
        assert_eq!(clean_path("\"b/odd name.py\""), "odd name.py");
    }

    #[test]
    fn blame_porcelain_is_shared_per_commit() {
        let out = format!(
            "{SHA} 15 15 2\n\
             author Sam Lee\n\
             author-mail <sam@example.com>\n\
             author-time 1690000000\n\
             author-tz +0000\n\
             summary fix token refresh race\n\
             filename src/auth.py\n\
             \t    with lock:\n\
             {SHA} 16 16\n\
             \t        return \"x\"\n"
        );
        let entries = parse_blame(&out);
        assert_eq!(entries.len(), 2);
        assert!(entries.iter().all(|e| e.author == "Sam Lee"));
        assert_eq!(entries[0].summary, "fix token refresh race");
        assert_eq!(entries[0].timestamp, 1_690_000_000);
        assert_eq!(entries[0].email, "sam@example.com");
    }

    #[test]
    fn blame_ignores_trailing_metadata_lines() {
        let out = format!(
            "{SHA} 1 1 1\n\
             author Dana Okafor\n\
             previous deadbeef\n\
             summary initial import\n\
             \timport time\n"
        );
        let entries = parse_blame(&out);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].author, "Dana Okafor");
    }
}
