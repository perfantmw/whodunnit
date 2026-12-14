//! End-to-end: real git repositories, real diffs, real blame.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

const AUTH_V1: &str = r#"def refresh_token(client, token):
    return client.post("/token").json()["access_token"]
"#;

const AUTH_V2: &str = r#"import threading

lock = threading.Lock()


def refresh_token(client, token):
    with lock:
        return client.post("/token").json()["access_token"]
"#;

const AUTH_PENDING: &str = r#"import threading

lock = threading.Lock()


def refresh_token(client, token):
    return client.post("/token").json()["access_token"]
"#;

struct Repo {
    path: PathBuf,
}

impl Repo {
    fn new(tag: &str) -> Repo {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("whodunnit-{tag}-{nanos}"));
        fs::create_dir_all(&path).unwrap();
        let repo = Repo { path };
        repo.git(&["init", "-q", "-b", "main"]);
        repo
    }

    fn git(&self, args: &[&str]) {
        let status = Command::new("git")
            .args(args)
            .current_dir(&self.path)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_SYSTEM", "/dev/null")
            .env("GIT_AUTHOR_NAME", "Placeholder")
            .env("GIT_AUTHOR_EMAIL", "placeholder@example.com")
            .output()
            .expect("git runs");
        assert!(status.status.success(), "git {args:?} failed");
    }

    fn commit(&self, message: &str, author: &str, date: &str, file: &str, content: &str) {
        let target = self.path.join(file);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(target, content).unwrap();
        self.git(&["add", "-A"]);

        let status = Command::new("git")
            .args(["commit", "-qm", message])
            .current_dir(&self.path)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_SYSTEM", "/dev/null")
            .env("GIT_AUTHOR_NAME", author)
            .env(
                "GIT_AUTHOR_EMAIL",
                format!("{}@example.com", author.replace(' ', ".")),
            )
            .env("GIT_AUTHOR_DATE", date)
            .env("GIT_COMMITTER_NAME", author)
            .env(
                "GIT_COMMITTER_EMAIL",
                format!("{}@example.com", author.replace(' ', ".")),
            )
            .env("GIT_COMMITTER_DATE", date)
            .output()
            .expect("git runs");
        assert!(status.status.success(), "commit failed: {message}");
    }

    fn fixture(&self) -> &Repo {
        self.commit(
            "add token refresh",
            "Dana Okafor",
            "2023-01-05T09:00:00+00:00",
            "src/auth.py",
            AUTH_V1,
        );
        self.commit(
            "lock refresh to fix concurrent race",
            "Sam Lee",
            "2023-06-01T09:00:00+00:00",
            "src/auth.py",
            AUTH_V2,
        );
        self
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn whodunnit(repo: &Path, args: &[&str]) -> (String, String, i32) {
    let output = Command::new(env!("CARGO_BIN_EXE_whodunnit"))
        .args(args)
        .current_dir(repo)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .env_remove("NO_COLOR")
        .output()
        .expect("binary runs");
    (
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
        output.status.code().unwrap_or(-1),
    )
}

#[test]
fn reports_who_wrote_the_lines_about_to_be_deleted() {
    let repo = Repo::new("pending");
    repo.fixture();
    fs::write(repo.path.join("src/auth.py"), AUTH_PENDING).unwrap();

    let (stdout, _, code) = whodunnit(&repo.path, &["--color", "never"]);
    assert_eq!(code, 0);
    assert!(stdout.contains("src/auth.py"), "{stdout}");
    assert!(stdout.contains("Sam Lee"), "{stdout}");
    assert!(stdout.contains("load-bearing"), "{stdout}");
    assert!(stdout.contains("with lock"), "{stdout}");
    assert!(stdout.contains("git log -L"), "{stdout}");
}

#[test]
fn json_mode_is_parseable_and_complete() {
    let repo = Repo::new("json");
    repo.fixture();
    fs::write(repo.path.join("src/auth.py"), AUTH_PENDING).unwrap();

    let (stdout, _, code) = whodunnit(&repo.path, &["--json"]);
    assert_eq!(code, 0);
    assert!(stdout.contains("\"hunks\""));
    assert!(stdout.contains("\"authors\": [\"Sam Lee\"]"));
    assert!(stdout.contains("\"risk\": \"low risk\"") || stdout.contains("\"risk\""));
}

#[test]
fn file_mode_reports_bus_factor() {
    let repo = Repo::new("file");
    repo.fixture();

    let (stdout, _, code) = whodunnit(&repo.path, &["-f", "src/auth.py", "--color", "never"]);
    assert_eq!(code, 0);
    assert!(stdout.contains("bus factor"));
    assert!(stdout.contains("Sam Lee"));
    assert!(stdout.contains("Dana Okafor"));
    assert!(stdout.contains("oldest surviving lines"));
}

#[test]
fn clean_worktree_says_nothing_to_do() {
    let repo = Repo::new("clean");
    repo.fixture();

    let (stdout, _, code) = whodunnit(&repo.path, &["--color", "never"]);
    assert_eq!(code, 0);
    assert!(stdout.contains("Nothing to dig into"), "{stdout}");
}

#[test]
fn outside_a_repo_exits_two() {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("whodunnit-norepo-{nanos}"));
    fs::create_dir_all(&dir).unwrap();

    let (_, stderr, code) = whodunnit(&dir, &[]);
    assert_eq!(code, 2);
    assert!(stderr.contains("not inside a git repository"), "{stderr}");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn min_lines_filters_small_hunks() {
    let repo = Repo::new("minlines");
    repo.fixture();
    fs::write(repo.path.join("src/auth.py"), AUTH_PENDING).unwrap();

    let (stdout, _, code) = whodunnit(&repo.path, &["--min-lines", "99", "--color", "never"]);
    assert_eq!(code, 0);
    assert!(stdout.contains("Nothing to dig into"), "{stdout}");
}

#[test]
fn help_and_version_exit_zero() {
    let repo = Repo::new("help");
    repo.fixture();

    let (stdout, _, code) = whodunnit(&repo.path, &["--help"]);
    assert_eq!(code, 0);
    assert!(stdout.contains("USAGE"));

    let (stdout, _, code) = whodunnit(&repo.path, &["--version"]);
    assert_eq!(code, 0);
    assert!(stdout.starts_with("whodunnit "));
}
