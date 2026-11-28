use std::{
    collections::HashSet,
    io::ErrorKind,
    path::{Component, Path, PathBuf},
    process::Command,
};

use crate::{config::Config, utils::fs::build_overrides};

/// Scope of Git-based file discovery.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum GitScope {
    /// Only files currently tracked in the Git index.
    TrackedOnly,
    /// Modified/untracked files in the working tree, or changed relative to a Git revision.
    Changed {
        reference: Option<String>,
        tracked_only: bool,
    },
}

fn bytes_to_path(bytes: &[u8]) -> PathBuf {
    #[cfg(unix)]
    {
        use std::{ffi::OsStr, os::unix::ffi::OsStrExt};
        PathBuf::from(OsStr::from_bytes(bytes))
    }
    #[cfg(not(unix))]
    {
        PathBuf::from(String::from_utf8_lossy(bytes).into_owned())
    }
}

fn run_git(dir: &Path, args: &[&str], pathspec: Option<&Path>) -> Result<Vec<u8>, String> {
    let mut cmd = Command::new("git");
    cmd.arg("-C").arg(dir).args(args);
    if let Some(ps) = pathspec {
        if !ps.as_os_str().is_empty() {
            cmd.arg("--").arg(ps);
        }
    }

    let output = cmd.output().map_err(|err| {
        if err.kind() == ErrorKind::NotFound {
            "git binary not found in PATH.".to_string()
        } else {
            format!("failed to execute git: {}", err)
        }
    })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        if stderr.is_empty() {
            return Err(format!("git {:?} exited with {}", args, output.status));
        }
        return Err(stderr);
    }

    Ok(output.stdout)
}

fn resolve_repo_root(anchor_dir: &Path, display_target: &Path) -> Result<PathBuf, String> {
    let mut cmd = Command::new("git");
    cmd.arg("-C")
        .arg(anchor_dir)
        .args(["rev-parse", "--show-toplevel"]);

    let output = cmd.output().map_err(|err| {
        if err.kind() == ErrorKind::NotFound {
            "git binary not found in PATH.".to_string()
        } else {
            format!("failed to execute git: {}", err)
        }
    })?;

    if !output.status.success() {
        return Err(format!(
            "'{}' is not inside a git repository.",
            display_target.display()
        ));
    }

    let root_str = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let root = PathBuf::from(root_str);
    std::fs::canonicalize(&root)
        .map_err(|e| format!("failed to resolve git repository root: {}", e))
}

fn verify_git_ref(repo_root: &Path, git_ref: &str) -> Result<(), String> {
    let mut cmd = Command::new("git");
    cmd.arg("-C")
        .arg(repo_root)
        .args(["rev-parse", "--verify", "--quiet", git_ref]);

    let output = cmd.output().map_err(|err| {
        if err.kind() == ErrorKind::NotFound {
            "git binary not found in PATH.".to_string()
        } else {
            format!("failed to execute git: {}", err)
        }
    })?;

    if !output.status.success() {
        return Err(format!("unknown git revision '{}'.", git_ref));
    }

    Ok(())
}

fn parse_nul_paths(stdout: &[u8]) -> Vec<PathBuf> {
    stdout
        .split(|&b| b == b'\0')
        .filter(|slice| !slice.is_empty())
        .map(bytes_to_path)
        .collect()
}

fn parse_porcelain_z(stdout: &[u8]) -> Vec<PathBuf> {
    let mut tokens = stdout.split(|&b| b == b'\0').filter(|s| !s.is_empty());
    let mut paths = Vec::new();

    while let Some(entry) = tokens.next() {
        if entry.len() < 4 {
            continue;
        }
        let x = entry[0];
        let y = entry[1];
        let path_bytes = &entry[3..];

        // Renames and copies emit a second NUL-terminated token for the source path.
        if matches!(x, b'R' | b'C') || matches!(y, b'R' | b'C') {
            let _ = tokens.next();
        }

        if x == b'D' || y == b'D' {
            continue;
        }

        paths.push(bytes_to_path(path_bytes));
    }

    paths
}

fn is_overridden(ov: &ignore::overrides::Override, path: &Path) -> bool {
    if ov.matched(path, false).is_ignore() {
        return true;
    }
    let mut ancestor = path.parent();
    while let Some(dir) = ancestor {
        if dir.as_os_str().is_empty() || dir == Path::new(".") {
            break;
        }
        if ov.matched(dir, true).is_ignore() {
            return true;
        }
        ancestor = dir.parent();
    }
    false
}

fn has_hidden_component(path: &Path) -> bool {
    path.components().any(|comp| {
        if let Component::Normal(name) = comp {
            name.to_string_lossy().starts_with('.')
        } else {
            false
        }
    })
}

pub(crate) fn collect_git_files<A: AsRef<Path>>(
    paths: &[A],
    ignored_directories: &[&str],
    config: &Config,
    scope: &GitScope,
) -> Result<Vec<PathBuf>, String> {
    if paths.is_empty() {
        return Ok(Vec::new());
    }

    let overrides = build_overrides(paths, ignored_directories, config);
    let show_hidden = config.hidden.unwrap_or(false);
    let mut seen = HashSet::new();
    let mut results = Vec::new();

    for raw_path in paths {
        let input_path = raw_path.as_ref();
        let is_file_input = input_path.is_file();
        let anchor_dir = if input_path.is_dir() {
            input_path
        } else {
            input_path
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or_else(|| Path::new("."))
        };

        let canon_root = resolve_repo_root(anchor_dir, input_path)?;
        let canon_input = std::fs::canonicalize(input_path)
            .map_err(|e| format!("failed to resolve '{}': {}", input_path.display(), e))?;
        let rel_prefix = canon_input
            .strip_prefix(&canon_root)
            .unwrap_or_else(|_| Path::new(""));
        let pathspec = if rel_prefix.as_os_str().is_empty() {
            None
        } else {
            Some(rel_prefix)
        };

        let candidates = match scope {
            GitScope::TrackedOnly => {
                let out = run_git(&canon_root, &["ls-files", "-z"], pathspec)?;
                parse_nul_paths(&out)
            }
            GitScope::Changed {
                reference: None,
                tracked_only,
            } => {
                let untracked_flag = if *tracked_only {
                    "--untracked-files=no"
                } else {
                    "--untracked-files=all"
                };
                let out = run_git(
                    &canon_root,
                    &["status", "--porcelain=v1", "-z", untracked_flag],
                    pathspec,
                )?;
                parse_porcelain_z(&out)
            }
            GitScope::Changed {
                reference: Some(git_ref),
                ..
            } => {
                verify_git_ref(&canon_root, git_ref)?;
                let out = run_git(
                    &canon_root,
                    &["diff", "--name-only", "--diff-filter=ACMR", "-z", git_ref],
                    pathspec,
                )?;
                parse_nul_paths(&out)
            }
        };

        for repo_rel in candidates {
            let abs = canon_root.join(&repo_rel);
            if !abs.is_file() || !seen.insert(abs) {
                continue;
            }

            let rel_to_input = repo_rel.strip_prefix(rel_prefix).unwrap_or(&repo_rel);

            if !show_hidden && !is_file_input && has_hidden_component(rel_to_input) {
                continue;
            }

            let display_path = if is_file_input {
                input_path.to_path_buf()
            } else if input_path == Path::new(".") {
                rel_to_input.to_path_buf()
            } else {
                input_path.join(rel_to_input)
            };

            if let Some(ref ov) = overrides {
                if is_overridden(ov, &repo_rel) || is_overridden(ov, &display_path) {
                    continue;
                }
            }

            results.push(display_path);
        }
    }

    Ok(results)
}

#[cfg(test)]
mod tests {
    use std::{fs, process::Command};

    use tempfile::TempDir;

    use super::*;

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

    fn init_repo_with_commit(dir: &Path) {
        git(dir, &["init"]);
        git(dir, &["config", "user.email", "test@example.com"]);
        git(dir, &["config", "user.name", "Test User"]);
        fs::write(dir.join("main.rs"), "fn main() {}\n").unwrap();
        git(dir, &["add", "main.rs"]);
        git(dir, &["commit", "-m", "initial"]);
    }

    #[test]
    fn fails_explicitly_outside_git_repo() {
        let dir = TempDir::new().unwrap();
        fs::write(dir.path().join("main.rs"), "fn main() {}\n").unwrap();

        let err = collect_git_files(
            &[dir.path()],
            &[],
            &Config::default(),
            &GitScope::TrackedOnly,
        )
        .unwrap_err();
        assert!(err.contains("not inside a git repository"));

        let err = collect_git_files(
            &[dir.path()],
            &[],
            &Config::default(),
            &GitScope::Changed {
                reference: None,
                tracked_only: false,
            },
        )
        .unwrap_err();
        assert!(err.contains("not inside a git repository"));
    }

    #[test]
    fn tracked_only_excludes_untracked_files() {
        let dir = TempDir::new().unwrap();
        init_repo_with_commit(dir.path());
        fs::write(dir.path().join("scratch.rs"), "fn scratch() {}\n").unwrap();

        let files = collect_git_files(
            &[dir.path()],
            &[],
            &Config::default(),
            &GitScope::TrackedOnly,
        )
        .unwrap();

        assert_eq!(files.len(), 1);
        assert!(files[0].ends_with("main.rs"));
    }

    #[test]
    fn changed_working_tree_and_revision() {
        let dir = TempDir::new().unwrap();
        init_repo_with_commit(dir.path());

        // Clean repo yields empty list.
        let clean = collect_git_files(
            &[dir.path()],
            &[],
            &Config::default(),
            &GitScope::Changed {
                reference: None,
                tracked_only: false,
            },
        )
        .unwrap();
        assert!(clean.is_empty());

        // Untracked + modified files appear in working-tree changed mode.
        fs::write(dir.path().join("extra.rs"), "fn extra() {}\n").unwrap();
        fs::write(dir.path().join("main.rs"), "fn main() { println!(\"hi\"); }\n").unwrap();

        let changed = collect_git_files(
            &[dir.path()],
            &[],
            &Config::default(),
            &GitScope::Changed {
                reference: None,
                tracked_only: false,
            },
        )
        .unwrap();
        assert_eq!(changed.len(), 2);

        // When combined with tracked_only, untracked files are excluded.
        let tracked_changed = collect_git_files(
            &[dir.path()],
            &[],
            &Config::default(),
            &GitScope::Changed {
                reference: None,
                tracked_only: true,
            },
        )
        .unwrap();
        assert_eq!(tracked_changed.len(), 1);
        assert!(tracked_changed[0].ends_with("main.rs"));

        // Commit extra.rs and diff against HEAD~1.
        git(dir.path(), &["add", "extra.rs", "main.rs"]);
        git(dir.path(), &["commit", "-m", "second"]);

        let since_prev = collect_git_files(
            &[dir.path()],
            &[],
            &Config::default(),
            &GitScope::Changed {
                reference: Some("HEAD~1".to_string()),
                tracked_only: false,
            },
        )
        .unwrap();
        assert_eq!(since_prev.len(), 2);

        // Invalid revision fails explicitly.
        let bad_rev = collect_git_files(
            &[dir.path()],
            &[],
            &Config::default(),
            &GitScope::Changed {
                reference: Some("nonexistent-ref-xyz".to_string()),
                tracked_only: false,
            },
        )
        .unwrap_err();
        assert!(bad_rev.contains("unknown git revision"));
    }
}
