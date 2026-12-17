use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use merapi_testkit::{Compiler, Fixture, jdk, oracle};

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

type Outcome = Option<(bool, Vec<String>)>;

fn compare_all(
    fixtures: &[Fixture],
    jobs: usize,
    compare: impl Fn(usize, &Fixture) -> Outcome + Sync,
) -> Vec<Outcome> {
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
                    let outcome = compare(index, fixture);
                    results.lock().unwrap()[index] = Some(outcome);
                }
            });
        }
    });
    results
        .into_inner()
        .unwrap()
        .into_iter()
        .map(|result| result.expect("every fixture is compared"))
        .collect()
}

fn oracle_jobs() -> usize {
    std::env::var("MERAPI_ORACLE_JOBS")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .filter(|jobs| *jobs > 0)
        .unwrap_or_else(|| {
            std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(4)
                .div_ceil(2)
        })
}

fn read_list(path: &Path) -> BTreeSet<String> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect()
}

fn fixture_filter() -> Option<Vec<String>> {
    let value = std::env::var("MERAPI_ORACLE_FILTER").ok()?;
    let filters: Vec<String> = value
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_string)
        .collect();
    (!filters.is_empty()).then_some(filters)
}

fn selected_fixtures(root: &Path, filters: Option<&[String]>) -> Vec<Fixture> {
    let fixtures = Fixture::discover(root);
    let Some(filters) = filters else {
        return fixtures;
    };
    let selected = fixtures
        .into_iter()
        .filter(|fixture| filters.iter().any(|filter| fixture.name.contains(filter)))
        .collect::<Vec<_>>();
    assert!(
        !selected.is_empty(),
        "MERAPI_ORACLE_FILTER matches no fixture: {filters:?}"
    );
    selected
}

#[test]
fn fixtures_raw_diagnostics_match_javac() {
    let Some(jdk) = jdk::latest() else {
        eprintln!("no JDK found: raw diagnostics oracle skipped");
        return;
    };
    let filters = fixture_filter();
    assert!(
        filters.is_none() || std::env::var_os("MERAPI_ORACLE_WRITE_RAW").is_none(),
        "MERAPI_ORACLE_WRITE_RAW rewrites every expected list: unset MERAPI_ORACLE_FILTER"
    );
    let root = workspace_root().join("tests/fixtures");
    let list = root.join(format!("expected-raw-{}.txt", jdk.feature));
    let expected_pass = list.is_file().then(|| read_list(&list));
    let javac = Compiler::Javac(jdk.clone());
    let merapi = Compiler::Merapi {
        exe: PathBuf::from(env!("CARGO_BIN_EXE_merapi")),
        mode: "javac",
    };
    let work = tempfile::tempdir().unwrap();
    let fixtures = selected_fixtures(&root, filters.as_deref());
    let cache = std::env::var_os("MERAPI_ORACLE_NO_CACHE")
        .is_none()
        .then(|| PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("oracle-cache"));
    let results = compare_all(&fixtures, oracle_jobs(), |index, fixture| {
        if !fixture.supports(jdk.feature) {
            return None;
        }
        let dir = work.path().join(index.to_string());
        let comparison =
            oracle::compare_raw(&jdk, &javac, &merapi, fixture, &dir, cache.as_deref()).unwrap();
        Some((comparison.passed(), comparison.mismatches))
    });
    let mut regressions = Vec::new();
    let mut newly_passing = Vec::new();
    let mut matching = Vec::new();
    let (mut passed, mut exact, mut exact_passed, mut compared) = (0, 0, 0, 0);
    for (fixture, result) in fixtures.iter().zip(results) {
        let Some((ok, mismatches)) = result else {
            continue;
        };
        compared += 1;
        exact += usize::from(fixture.exact_stderr);
        if ok {
            passed += 1;
            exact_passed += usize::from(fixture.exact_stderr);
            matching.push(fixture.name.clone());
        }
        if std::env::var_os("MERAPI_ORACLE_WRITE_RAW").is_some() {
            continue;
        }
        let Some(expected_pass) = &expected_pass else {
            continue;
        };
        let expected = expected_pass.contains(&fixture.name);
        if ok && !expected && filters.is_none() {
            newly_passing.push(fixture.name.clone());
        } else if !ok && expected {
            regressions.push(format!("{}:\n{}", fixture.name, mismatches.join("\n")));
        }
    }
    eprintln!(
        "raw diagnostics oracle {}: {passed}/{compared} fixtures match, {exact_passed}/{exact} exact-stderr fixtures",
        jdk.version
    );
    if std::env::var_os("MERAPI_ORACLE_WRITE_RAW").is_some() {
        let mut text = matching.join("\n");
        text.push('\n');
        std::fs::write(&list, text).unwrap();
        return;
    }
    assert!(
        regressions.is_empty(),
        "raw diagnostics regressions:\n{}",
        regressions.join("\n\n")
    );
    assert!(
        newly_passing.is_empty(),
        "fixtures now matching with -XDrawDiagnostics, add them to {}: {newly_passing:?}",
        list.display()
    );
}

#[test]
fn fixtures_match_javac() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        eprintln!("no JDK found: oracle tests skipped");
        return;
    };
    let root = workspace_root().join("tests/fixtures");
    let expected_pass = read_list(&root.join("expected-pass.txt"));
    let filters = fixture_filter();
    let javac = Compiler::Javac(jdk.clone());
    let merapi = Compiler::Merapi {
        exe: PathBuf::from(env!("CARGO_BIN_EXE_merapi")),
        mode: "javac",
    };
    let work = tempfile::tempdir().unwrap();
    let fixtures = selected_fixtures(&root, filters.as_deref());
    assert!(!fixtures.is_empty());
    let jobs = oracle_jobs();
    let cache = std::env::var_os("MERAPI_ORACLE_NO_CACHE")
        .is_none()
        .then(|| PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("oracle-cache"));
    let results = compare_all(&fixtures, jobs, |index, fixture| {
        if !fixture.supports(jdk.feature) {
            return None;
        }
        let dir = work.path().join(index.to_string());
        let comparison =
            oracle::compare_cached(&jdk, &javac, &merapi, fixture, &dir, cache.as_deref()).unwrap();
        Some((comparison.passed(), comparison.mismatches))
    });
    let mut regressions = Vec::new();
    let mut newly_passing = Vec::new();
    let mut passed = 0;
    let mut skipped = 0;
    for (fixture, result) in fixtures.iter().zip(results) {
        let Some((ok, mismatches)) = result else {
            skipped += 1;
            continue;
        };
        let expected = expected_pass.contains(&fixture.name);
        if ok {
            passed += 1;
            if !expected && filters.is_none() {
                newly_passing.push(fixture.name.clone());
            }
        } else if expected {
            regressions.push(format!("{}:\n{}", fixture.name, mismatches.join("\n")));
        }
    }
    eprintln!(
        "oracle {}: {passed}/{} fixtures match ({skipped} need another JDK)",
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
