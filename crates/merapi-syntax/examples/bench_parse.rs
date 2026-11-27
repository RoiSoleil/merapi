use std::time::{Duration, Instant};

fn collect(dir: &std::path::Path, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, out);
        } else if path.extension().is_some_and(|e| e == "java")
            && let Ok(text) = std::fs::read_to_string(&path)
        {
            out.push(text);
        }
    }
}

fn best_of(runs: usize, mut f: impl FnMut()) -> Duration {
    let mut best = Duration::MAX;
    for _ in 0..runs {
        let start = Instant::now();
        f();
        best = best.min(start.elapsed());
    }
    best
}

fn main() {
    let Some(dir) = std::env::args().nth(1) else {
        eprintln!("usage: bench_parse <directory>");
        std::process::exit(2);
    };
    let mut files = Vec::new();
    collect(std::path::Path::new(&dir), &mut files);
    if files.is_empty() {
        eprintln!("no java files under {dir}");
        std::process::exit(2);
    }
    let lines: usize = files.iter().map(|f| f.lines().count()).sum();
    let bytes: usize = files.iter().map(|f| f.len()).sum();
    let lex = best_of(5, || {
        for f in &files {
            std::hint::black_box(merapi_syntax::tokenize(f));
        }
    });
    let parse = best_of(5, || {
        for f in &files {
            std::hint::black_box(merapi_syntax::parse(f));
        }
    });
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let parallel = best_of(5, || {
        std::thread::scope(|s| {
            for chunk in files.chunks(files.len().div_ceil(threads)) {
                s.spawn(move || {
                    for f in chunk {
                        std::hint::black_box(merapi_syntax::parse(f));
                    }
                });
            }
        });
    });
    println!(
        "{} files, {lines} lines, {bytes} bytes: lex {lex:?}, parse {parse:?} ({:.0} lines/ms), parse on {threads} threads {parallel:?}",
        files.len(),
        lines as f64 / parse.as_secs_f64() / 1000.0
    );
}
