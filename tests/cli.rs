use std::{fs, path::Path, process::Command};

use tempfile::TempDir;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_kodestats")
}

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .expect("git command should run");
    assert!(
        out.status.success(),
        "git {:?} failed: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn total_only_outputs_single_integer() {
    let dir = TempDir::new().unwrap();
    fs::write(dir.path().join("a.rs"), "fn a() {}\nfn b() {}\n").unwrap();

    let out = Command::new(bin())
        .arg("--total-only")
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "2");
}

#[test]
fn dirs_groups_by_depth_and_exports_json_csv_md() {
    let dir = TempDir::new().unwrap();
    fs::create_dir_all(dir.path().join("src/nested")).unwrap();
    fs::create_dir_all(dir.path().join("crates/core")).unwrap();
    fs::write(dir.path().join("root.rs"), "fn root() {}\n").unwrap();
    fs::write(dir.path().join("src/lib.rs"), "fn lib() {}\n").unwrap();
    fs::write(
        dir.path().join("src/nested/mod.rs"),
        "fn m1() {}\nfn m2() {}\n",
    )
    .unwrap();
    fs::write(dir.path().join("crates/core/lib.rs"), "fn c() {}\n").unwrap();

    let csv_out = Command::new(bin())
        .args(["-d", "2", "-o", "csv"])
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(csv_out.status.success());
    let csv = String::from_utf8_lossy(&csv_out.stdout);
    assert!(csv.contains("directory,files,lines,code,comments,blanks,percentage"));
    assert!(csv.contains(".,1,1,1,0,0,"));
    assert!(csv.contains("crates/core,1,1,1,0,0,"));
    assert!(csv.contains("src,1,1,1,0,0,"));
    assert!(csv.contains("src/nested,1,2,2,0,0,"));

    let md_out = Command::new(bin())
        .args(["--dirs", "-o", "md"])
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(md_out.status.success());
    let md = String::from_utf8_lossy(&md_out.stdout);
    assert!(md.contains("| Directory | Files |"));
    assert!(md.contains("| src | 2 | 3 | 3 |"));

    let zero_out = Command::new(bin())
        .args(["-d", "0"])
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(!zero_out.status.success());
}

#[test]
fn top_defaults_to_ten_and_cleans_dot_slash() {
    let dir = TempDir::new().unwrap();
    for i in 0..12 {
        let body = "fn f() {}\n".repeat(i + 1);
        fs::write(dir.path().join(format!("f{:02}.rs", i)), body).unwrap();
    }

    let out = Command::new(bin())
        .current_dir(dir.path())
        .arg("--top")
        .output()
        .unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("Top 10 files"));
    assert!(!stdout.contains("./f11.rs"));
    assert!(stdout.contains("f11.rs"));
}

#[test]
fn code_only_and_no_tests_cli_flags() {
    let dir = TempDir::new().unwrap();
    fs::create_dir_all(dir.path().join("tests")).unwrap();
    fs::write(dir.path().join("main.rs"), "fn main() {}\n").unwrap();
    fs::write(dir.path().join("README.md"), "# doc\n").unwrap();
    fs::write(dir.path().join("tests/test_a.rs"), "fn t() {}\n").unwrap();

    let out = Command::new(bin())
        .args(["--code-only", "--no-tests", "--total-only"])
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "1");
}

#[test]
fn git_flags_fail_explicitly_outside_repo_and_succeed_inside_repo() {
    let non_git = TempDir::new().unwrap();
    fs::write(non_git.path().join("a.rs"), "fn a() {}\n").unwrap();

    let out = Command::new(bin())
        .arg("--tracked-only")
        .arg(non_git.path())
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("not inside a git repository"));

    let out = Command::new(bin())
        .arg("--changed")
        .arg(non_git.path())
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("not inside a git repository"));

    let repo = TempDir::new().unwrap();
    git(repo.path(), &["init"]);
    git(repo.path(), &["config", "user.email", "test@example.com"]);
    git(repo.path(), &["config", "user.name", "Test User"]);
    fs::write(repo.path().join("tracked.rs"), "fn a() {}\n").unwrap();
    git(repo.path(), &["add", "tracked.rs"]);
    git(repo.path(), &["commit", "-m", "init"]);

    // Clean repo: --changed reports 0 with exit 0.
    let clean = Command::new(bin())
        .args(["--changed", "--total-only"])
        .arg(repo.path())
        .output()
        .unwrap();
    assert!(clean.status.success());
    assert_eq!(String::from_utf8_lossy(&clean.stdout).trim(), "0");

    // Untracked file: excluded by --tracked-only, included by --changed.
    fs::write(repo.path().join("untracked.rs"), "fn b() {}\nfn c() {}\n").unwrap();
    let tracked = Command::new(bin())
        .args(["--tracked-only", "--total-only"])
        .arg(repo.path())
        .output()
        .unwrap();
    assert!(tracked.status.success());
    assert_eq!(String::from_utf8_lossy(&tracked.stdout).trim(), "1");

    let changed = Command::new(bin())
        .args(["--changed", "--total-only"])
        .arg(repo.path())
        .output()
        .unwrap();
    assert!(changed.status.success());
    assert_eq!(String::from_utf8_lossy(&changed.stdout).trim(), "2");

    // Directory overrides (-e and --no-tests) apply in Git-filtered modes as well.
    fs::create_dir_all(repo.path().join("tests")).unwrap();
    fs::write(repo.path().join("tests/it.rs"), "fn t() {}\nfn u() {}\n").unwrap();
    git(repo.path(), &["add", "tests/it.rs"]);
    git(repo.path(), &["commit", "-m", "add test"]);

    let with_tests = Command::new(bin())
        .args(["--tracked-only", "--total-only"])
        .arg(repo.path())
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&with_tests.stdout).trim(), "3");

    let no_tests = Command::new(bin())
        .args(["--tracked-only", "--no-tests", "--total-only"])
        .arg(repo.path())
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&no_tests.stdout).trim(), "1");

    let excluded_dir = Command::new(bin())
        .args(["--tracked-only", "-e", "tests", "--total-only"])
        .arg(repo.path())
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&excluded_dir.stdout).trim(), "1");
}
