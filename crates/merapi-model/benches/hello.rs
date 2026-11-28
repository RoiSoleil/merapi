use std::hint::black_box;
use std::time::{Duration, Instant};

use merapi_jimage::Platform;
use merapi_model::{Model, ModelOptions};
use merapi_testkit::jdk;

fn median(mut samples: Vec<Duration>) -> Duration {
    samples.sort();
    samples[samples.len() / 2]
}

fn micros(d: Duration) -> String {
    format!("{:.1} µs", d.as_secs_f64() * 1e6)
}

fn hello(java_home: &std::path::Path) -> [Duration; 5] {
    let t0 = Instant::now();
    let platform = Platform::current(java_home).unwrap();
    let model = Model::new(ModelOptions {
        platform: Some(platform),
        class_path: Vec::new(),
        ..Default::default()
    })
    .unwrap();
    let t1 = Instant::now();
    let system = model.find("java/lang/System").unwrap();
    let t2 = Instant::now();
    let out = model.find_field(system, "out").unwrap().found().unwrap();
    let ty = model.field(out).unwrap().ty.clone();
    let print_stream = ty.class_id().unwrap();
    let t3 = Instant::now();
    let println = model.methods_named(print_stream, "println").unwrap();
    let t4 = Instant::now();
    black_box((println.len(), model.class_name(print_stream)));
    [t1 - t0, t2 - t1, t3 - t2, t4 - t3, t4 - t0]
}

fn string_supertypes(model: &Model) -> usize {
    let string = model.find("java/lang/String").unwrap();
    model.complete(string).unwrap();
    model.self_and_supertypes(string).unwrap().len()
}

fn main() {
    let Some(jdk) = jdk::latest() else {
        eprintln!("no JDK found");
        return;
    };
    println!("JDK {} at {}", jdk.version, jdk.home.display());
    let runs: Vec<[Duration; 5]> = (0..50).map(|_| hello(&jdk.home)).collect();
    let labels = [
        "open platform + model",
        "find java/lang/System",
        "complete System + field out type",
        "println overloads on PrintStream",
        "Hello World lookups total",
    ];
    for (i, label) in labels.iter().enumerate() {
        println!(
            "{label:<36} {}",
            micros(median(runs.iter().map(|r| r[i]).collect()))
        );
    }
    let samples: Vec<Duration> = (0..50)
        .map(|_| {
            let model = Model::new(ModelOptions {
                platform: Some(Platform::current(&jdk.home).unwrap()),
                class_path: Vec::new(),
                ..Default::default()
            })
            .unwrap();
            let start = Instant::now();
            black_box(string_supertypes(&model));
            start.elapsed()
        })
        .collect();
    println!(
        "{:<36} {}",
        "complete String + supertypes (cold)",
        micros(median(samples))
    );
    let samples: Vec<Duration> = (0..50)
        .map(|_| {
            let model = Model::new(ModelOptions {
                platform: Some(Platform::current(&jdk.home).unwrap()),
                class_path: Vec::new(),
                ..Default::default()
            })
            .unwrap();
            model.complete(model.object_class()).unwrap();
            let start = Instant::now();
            black_box(string_supertypes(&model));
            start.elapsed()
        })
        .collect();
    println!(
        "{:<36} {}",
        "complete String + supertypes (warm)",
        micros(median(samples))
    );
    let samples: Vec<Duration> = (0..10)
        .map(|_| {
            let model = Model::new(ModelOptions {
                platform: Some(Platform::current(&jdk.home).unwrap()),
                class_path: Vec::new(),
                ..Default::default()
            })
            .unwrap();
            let start = Instant::now();
            let package = model.lookup_package(merapi_model::ModuleId::UNNAMED, "java/util");
            for &name in model.package_classes(package) {
                let class = model.find(name.as_str()).unwrap();
                black_box(model.complete(class).unwrap());
            }
            start.elapsed()
        })
        .collect();
    println!(
        "{:<36} {}",
        "complete every java.util class",
        micros(median(samples))
    );
}
