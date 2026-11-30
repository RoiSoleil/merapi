use std::path::{Path, PathBuf};
use std::process::Command;

fn git(dir: &Path, args: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8(output.stdout).ok()?;
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

fn repository(manifest_dir: &Path) -> Option<(PathBuf, PathBuf)> {
    let paths = git(
        manifest_dir,
        &[
            "rev-parse",
            "--show-toplevel",
            "--git-dir",
            "--git-common-dir",
        ],
    )?;
    let mut paths = paths.lines().map(|p| manifest_dir.join(p));
    let (top, git_dir, common_dir) = (paths.next()?, paths.next()?, paths.next()?);
    let workspace = manifest_dir.parent()?.parent()?;
    (top.canonicalize().ok()? == workspace.canonicalize().ok()?).then_some((git_dir, common_dir))
}

fn watch(git_dir: &Path, common_dir: &Path) {
    let head = git_dir.join("HEAD");
    let mut watched = vec![common_dir.join("packed-refs")];
    if let Ok(text) = std::fs::read_to_string(&head)
        && let Some(reference) = text.trim().strip_prefix("ref: ")
    {
        watched.push(common_dir.join(reference));
    }
    watched.push(head);
    for path in watched.into_iter().filter(|p| p.is_file()) {
        println!("cargo:rerun-if-changed={}", path.display());
    }
}

fn commit(manifest_dir: &Path) -> String {
    let found = repository(manifest_dir).and_then(|(git_dir, common_dir)| {
        let line = git(
            manifest_dir,
            &["log", "-1", "--date=short", "--format=%h %cd"],
        )?;
        watch(&git_dir, &common_dir);
        Some(line)
    });
    found.unwrap_or_else(|| {
        std::env::var("GITHUB_SHA")
            .map(|sha| sha.trim().chars().take(7).collect())
            .unwrap_or_default()
    })
}

fn main() {
    println!("cargo:rerun-if-env-changed=GITHUB_SHA");
    let manifest_dir = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap_or_default());
    let commit = commit(&manifest_dir);
    println!("cargo:rustc-env=MERAPI_COMMIT={commit}");
}
