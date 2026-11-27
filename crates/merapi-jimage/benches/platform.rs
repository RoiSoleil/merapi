use std::hint::black_box;
use std::time::{Duration, Instant};

use merapi_jimage::{LocationKind, Platform};
use merapi_testkit::jdk;

const LOOKUPS: [&str; 8] = [
    "java/lang/Object",
    "java/lang/String",
    "java/util/Map$Entry",
    "java/util/concurrent/ConcurrentHashMap",
    "java/io/InputStream",
    "java/lang/invoke/MethodHandle",
    "java/net/URI",
    "java/time/LocalDate",
];

fn median(mut samples: Vec<Duration>) -> Duration {
    samples.sort();
    samples[samples.len() / 2]
}

fn time<T>(iterations: usize, mut f: impl FnMut() -> T) -> Duration {
    let samples = (0..iterations)
        .map(|_| {
            let start = Instant::now();
            black_box(f());
            start.elapsed()
        })
        .collect();
    median(samples)
}

fn micros(d: Duration) -> String {
    format!("{:.1} µs", d.as_secs_f64() * 1e6)
}

fn millis(d: Duration) -> String {
    format!("{:.2} ms", d.as_secs_f64() * 1e3)
}

fn enumerate(platform: &Platform) -> usize {
    let mut count = 0;
    for package in platform.packages().unwrap() {
        count += platform.classes(None, &package).unwrap().len();
    }
    count
}

fn lookup_all(platform: &Platform) -> usize {
    LOOKUPS
        .iter()
        .map(|name| {
            platform
                .find_class(name)
                .unwrap()
                .map_or(0, |c| c.bytes.len())
        })
        .sum()
}

fn report(label: &str, open: impl Fn() -> Platform) {
    let open_time = time(50, &open);
    let first = time(30, || {
        let p = open();
        p.find_class("java/lang/Object")
            .unwrap()
            .map(|c| c.bytes.len())
    });
    let platform = open();
    lookup_all(&platform);
    let lookup = time(200, || lookup_all(&platform)) / LOOKUPS.len() as u32;
    let classes = enumerate(&platform);
    let enumeration = time(5, || enumerate(&platform));
    println!(
        "| {label} | {} | {} | {} | {} | {classes} |",
        micros(open_time),
        micros(first),
        micros(lookup),
        millis(enumeration)
    );
}

fn main() {
    if std::env::args().any(|a| a == "--test" || a == "--list") {
        return;
    }
    let jdks: Vec<_> = jdk::discover()
        .into_iter()
        .filter(|j| j.home.join("lib/modules").is_file())
        .collect();
    if jdks.is_empty() {
        eprintln!("no JDK with lib/modules found");
        return;
    }
    println!(
        "| platform | open | open + first lookup | lookup | enumerate all classes | classes |"
    );
    println!("|---|---|---|---|---|---|");
    for jdk in &jdks {
        let home = jdk.home.clone();
        report(&format!("JDK {} current", jdk.feature), || {
            Platform::current(&home).unwrap()
        });
        let releases = Platform::supported_releases(&home).unwrap_or_default();
        for release in releases
            .iter()
            .copied()
            .filter(|&r| r == 8 || r == jdk.feature - 1 || r == jdk.feature)
        {
            report(&format!("JDK {} --release {release}", jdk.feature), || {
                Platform::release(&home, release).unwrap()
            });
        }
        let platform = Platform::current(&home).unwrap();
        let image = platform.image().unwrap();
        let scan = time(5, || {
            image
                .entries()
                .filter_map(Result::ok)
                .filter(|l| matches!(l.kind(), Ok(LocationKind::Resource)))
                .count()
        });
        println!(
            "| JDK {} raw jimage entry scan | | | | {} | |",
            jdk.feature,
            millis(scan)
        );
    }
}
