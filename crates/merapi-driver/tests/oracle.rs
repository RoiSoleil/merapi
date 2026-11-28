use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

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
    let fixtures = Fixture::discover(&root);
    assert!(!fixtures.is_empty());
    let jobs = std::env::var("MERAPI_ORACLE_JOBS")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .filter(|jobs| *jobs > 0)
        .unwrap_or_else(|| {
            std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(4)
                .div_ceil(2)
        });
    let cache = std::env::var_os("MERAPI_ORACLE_NO_CACHE")
        .is_none()
        .then(|| PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("oracle-cache"));
    let next = AtomicUsize::new(0);
    let results = Mutex::new(vec![None; fixtures.len()]);
    std::thread::scope(|scope| {
        for _ in 0..jobs.min(fixtures.len()) {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some(fixture) = fixtures.get(index) else {
                        break;
                    };
                    let outcome = if fixture.min_jdk.is_some_and(|min| jdk.feature < min) {
                        None
                    } else {
                        let dir = work.path().join(index.to_string());
                        let comparison = oracle::compare_cached(
                            &jdk,
                            &javac,
                            &merapi,
                            fixture,
                            &dir,
                            cache.as_deref(),
                        )
                        .unwrap();
                        Some((comparison.passed(), comparison.mismatches))
                    };
                    results.lock().unwrap()[index] = Some(outcome);
                }
            });
        }
    });
    let mut regressions = Vec::new();
    let mut newly_passing = Vec::new();
    let mut passed = 0;
    let mut skipped = 0;
    for (fixture, result) in fixtures.iter().zip(results.into_inner().unwrap()) {
        let Some((ok, mismatches)) = result.expect("every fixture is compared") else {
            skipped += 1;
            continue;
        };
        let expected = expected_pass.contains(&fixture.name);
        if ok {
            passed += 1;
            if !expected {
                newly_passing.push(fixture.name.clone());
            }
        } else if expected {
            regressions.push(format!("{}:\n{}", fixture.name, mismatches.join("\n")));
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
