use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|e| e.path());
    for entry in entries {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, out);
        } else if path.extension().is_some_and(|e| e == "java") {
            out.push(path);
        }
    }
}

#[test]
#[ignore]
fn parse_corpus() {
    let Ok(root) = std::env::var("MERAPI_PARSE_CORPUS") else {
        eprintln!("MERAPI_PARSE_CORPUS is not set");
        return;
    };
    let mut files = Vec::new();
    collect(Path::new(&root), &mut files);
    let mut failed = 0usize;
    let mut not_lossless = 0usize;
    let mut skipped = 0usize;
    let mut bytes = 0usize;
    let mut lines = 0usize;
    let mut total = Duration::ZERO;
    let verbose = std::env::var("MERAPI_PARSE_CORPUS_VERBOSE").is_ok();
    for path in &files {
        let Ok(raw) = std::fs::read(path) else {
            skipped += 1;
            continue;
        };
        let text = match String::from_utf8(raw) {
            Ok(text) => text,
            Err(e) => String::from_utf8_lossy(e.as_bytes()).into_owned(),
        };
        bytes += text.len();
        lines += text.lines().count();
        if std::env::var("MERAPI_PARSE_CORPUS_TRACE").is_ok() {
            println!("PARSING {}", path.display());
        }
        let start = Instant::now();
        let parse = merapi_syntax::parse_with(&text, merapi_syntax::ParseOptions::for_path(path));
        total += start.elapsed();
        if parse.syntax_node().text().to_string() != text {
            not_lossless += 1;
            println!("NOT LOSSLESS {}", path.display());
        }
        if parse.has_errors() {
            failed += 1;
            let first = &parse.errors()[0];
            let offset: usize = first.range.start().into();
            let line = text[..offset.min(text.len())].matches('\n').count() + 1;
            println!(
                "ERRORS {} ({} errors, first at line {}: {} {:?})",
                path.display(),
                parse.errors().len(),
                line,
                first.key.javac,
                first.args
            );
            if verbose {
                for e in parse.errors() {
                    let offset: usize = e.range.start().into();
                    let line = text[..offset.min(text.len())].matches('\n').count() + 1;
                    println!("    line {}: {} {:?}", line, e.key.javac, e.args);
                }
            }
        }
    }
    println!(
        "parsed {} files ({} lines, {} bytes) in {:?}: {} with errors, {} not lossless, {} skipped",
        files.len(),
        lines,
        bytes,
        total,
        failed,
        not_lossless,
        skipped
    );
    if std::env::var("MERAPI_PARSE_CORPUS_STRICT").is_ok() {
        assert_eq!(failed, 0);
    }
    assert_eq!(not_lossless, 0);
}
