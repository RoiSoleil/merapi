use std::path::PathBuf;
use std::time::Duration;

use merapi_testkit::{Compiler, Fixture, jdk, oracle};

fn median(mut samples: Vec<Duration>) -> Duration {
    samples.sort();
    samples[samples.len() / 2]
}

fn main() {
    let mut args = std::env::args().skip(1);
    let merapi = std::path::absolute(
        args.next()
            .unwrap_or_else(|| "target/release/merapi".to_string()),
    )
    .expect("merapi path");
    let root = PathBuf::from(args.next().unwrap_or_else(|| "tests/fixtures".to_string()));
    let iterations: usize = args.next().and_then(|n| n.parse().ok()).unwrap_or(5).max(1);
    let Some(jdk) = jdk::latest() else {
        eprintln!("no JDK found");
        std::process::exit(2);
    };
    let compilers = [
        Compiler::Javac(jdk.clone()),
        Compiler::Merapi {
            exe: merapi,
            mode: "javac",
        },
    ];
    let work = tempfile::tempdir().expect("temporary directory");
    println!(
        "| fixture | {} | {} | speedup |",
        compilers[0].name(),
        compilers[1].name()
    );
    println!("|---|---|---|---|");
    for (index, fixture) in Fixture::discover(&root).iter().enumerate() {
        if fixture.min_jdk.is_some_and(|min| jdk.feature < min) {
            continue;
        }
        let mut medians = Vec::new();
        let mut all_ok = true;
        for (c, compiler) in compilers.iter().enumerate() {
            let mut samples = Vec::new();
            for i in 0..iterations {
                let out = work.path().join(format!("{index}-{c}-{i}"));
                match oracle::compile(compiler, fixture, &out) {
                    Ok(outcome) => {
                        all_ok &= outcome.success;
                        samples.push(outcome.elapsed);
                    }
                    Err(error) => {
                        eprintln!("{}: {error}", compiler.name());
                        std::process::exit(2);
                    }
                }
            }
            medians.push(median(samples));
        }
        let speedup = medians[0].as_secs_f64() / medians[1].as_secs_f64().max(1e-9);
        println!(
            "| {}{} | {:.1} ms | {:.1} ms | {:.1}x |",
            fixture.name,
            if all_ok { "" } else { " (failed)" },
            medians[0].as_secs_f64() * 1000.0,
            medians[1].as_secs_f64() * 1000.0,
            speedup
        );
    }
}
