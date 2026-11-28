use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use merapi_testkit::{Compiler, Fixture, jdk, oracle};

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn fixtures_match_javac() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        eprintln!("no JDK found: oracle tests skipped");
        return;
    };
    let root = workspace_root().join("tests/fixtures");
    let expected_pass: BTreeSet<String> = std::fs::read_to_string(root.join("expected-pass.txt"))
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect();
    let javac = Compiler::Javac(jdk.clone());
    let merapi = Compiler::Merapi {
        exe: PathBuf::from(env!("CARGO_BIN_EXE_merapi")),
        mode: "javac",
    };
    let work = tempfile::tempdir().unwrap();
    let mut regressions = Vec::new();
    let mut newly_passing = Vec::new();
    let mut passed = 0;
    let fixtures = Fixture::discover(&root);
    assert!(!fixtures.is_empty());
    let mut skipped = 0;
    for (index, fixture) in fixtures.iter().enumerate() {
        if fixture.min_jdk.is_some_and(|min| jdk.feature < min) {
            skipped += 1;
            continue;
        }
        let dir = work.path().join(index.to_string());
        let comparison = oracle::compare(&jdk, &javac, &merapi, fixture, &dir).unwrap();
        let expected = expected_pass.contains(&fixture.name);
        if comparison.passed() {
            passed += 1;
            if !expected {
                newly_passing.push(fixture.name.clone());
            }
        } else if expected {
            regressions.push(format!(
                "{}:\n{}",
                fixture.name,
                comparison.mismatches.join("\n")
            ));
        }
    }
    eprintln!(
        "oracle {}: {passed}/{} fixtures match ({skipped} need a newer JDK)",
        jdk.version,
        fixtures.len() - skipped
    );
    assert!(
        regressions.is_empty(),
        "regressions:\n{}",
        regressions.join("\n\n")
    );
    assert!(
        newly_passing.is_empty(),
        "fixtures now passing, add them to tests/fixtures/expected-pass.txt: {newly_passing:?}"
    );
}
