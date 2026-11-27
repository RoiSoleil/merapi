mod common;

use std::io::Read;
use std::path::PathBuf;

use merapi_classfile::ClassFile;
use merapi_classfile::write::{Mode, from_class};

const JARS: &[&str] = &[
    "com/google/guava/guava/33.7.2-jre/guava-33.7.2-jre.jar",
    "org/eclipse/jdt/ecj/3.47.0-SNAPSHOT/ecj-3.47.0-SNAPSHOT.jar",
    "org/eclipse/jdt/org.eclipse.jdt.core/3.32.0/org.eclipse.jdt.core-3.32.0.jar",
    "org/jetbrains/kotlin/kotlin-compiler-embeddable/2.4.21/kotlin-compiler-embeddable-2.4.21.jar",
    "com/android/tools/r8/9.4.14/r8-9.4.14.jar",
    "org/scalatest/scalatest_2.11/2.2.4/scalatest_2.11-2.2.4.jar",
    "org/apache/groovy/groovy/6.0.0/groovy-6.0.0.jar",
    "org/codehaus/groovy/groovy-all/2.4.21/groovy-all-2.4.21.jar",
    "org/hibernate/orm/hibernate-core/7.4.15.Final/hibernate-core-7.4.15.Final.jar",
    "com/ibm/icu/icu4j/78.3/icu4j-78.3.jar",
    "org/bouncycastle/bcprov-jdk18on/1.85/bcprov-jdk18on-1.85.jar",
    "net/bytebuddy/byte-buddy/1.18.3/byte-buddy-1.18.3.jar",
    "it/unimi/dsi/fastutil/6.5.6/fastutil-6.5.6.jar",
    "org/graalvm/compiler/compiler/19.3.6/compiler-19.3.6.jar",
    "org/graalvm/truffle/truffle-api/21.3.12/truffle-api-21.3.12.jar",
    "com/google/errorprone/javac/9+181-r4173-1/javac-9+181-r4173-1.jar",
    "com/h2database/h2/2.5.252/h2-2.5.252.jar",
    "xalan/xalan/2.7.2/xalan-2.7.2.jar",
    "com/mysql/mysql-connector-j/8.3.0/mysql-connector-j-8.3.0.jar",
    "com/amazonaws/aws-java-sdk/1.6.4/aws-java-sdk-1.6.4.jar",
    "org/testcontainers/testcontainers/1.21.4/testcontainers-1.21.4.jar",
    "org/apache/hive/hive-exec/4.0.1/hive-exec-4.0.1.jar",
];

pub fn jar_paths() -> Vec<PathBuf> {
    if let Ok(list) = std::env::var("MERAPI_JARS") {
        return std::env::split_paths(&list).collect();
    }
    let Some(home) = std::env::var_os("HOME") else {
        return Vec::new();
    };
    let repo = PathBuf::from(home).join(".m2/repository");
    JARS.iter()
        .map(|j| repo.join(j))
        .filter(|p| p.is_file())
        .collect()
}

#[test]
#[ignore]
fn maven_jars_round_trip() {
    let jars = jar_paths();
    assert!(!jars.is_empty(), "no jar found");
    let mut total = 0usize;
    let mut parse_errors = 0usize;
    let mut walk_errors = 0usize;
    let mut rebuilt = 0usize;
    let mut rebuild_errors = 0usize;
    let mut mismatches = Vec::new();
    let mut samples = Vec::new();
    for jar in &jars {
        let file = std::fs::File::open(jar).unwrap();
        let mut zip = zip::ZipArchive::new(file).unwrap();
        let mut classes = 0;
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i).unwrap();
            if !entry.name().ends_with(".class") {
                continue;
            }
            let name = entry.name().to_string();
            let mut bytes = Vec::with_capacity(entry.size() as usize);
            entry.read_to_end(&mut bytes).unwrap();
            classes += 1;
            total += 1;
            let cf = match ClassFile::parse(&bytes) {
                Ok(cf) => cf,
                Err(e) => {
                    parse_errors += 1;
                    if samples.len() < 20 {
                        samples.push(format!("parse {name}: {e}"));
                    }
                    continue;
                }
            };
            if let Err(e) = common::walk(&bytes) {
                walk_errors += 1;
                if samples.len() < 20 {
                    samples.push(format!("decode {name}: {e}"));
                }
            }
            let out = from_class(&cf, Mode::Preserve).and_then(|mut b| {
                b.to_bytes().map_err(|_| {
                    merapi_classfile::Error::new(merapi_classfile::ErrorKind::BadInstruction, 0)
                })
            });
            match out {
                Ok(out) if out == bytes => {}
                _ => mismatches.push(format!("{}!{name}", jar.display())),
            }
            match from_class(
                &cf,
                Mode::Rebuild {
                    compute_maxs: false,
                },
            ) {
                Ok(mut b) => match b.to_bytes() {
                    Ok(out) => {
                        if common::walk(&out).is_ok() {
                            rebuilt += 1;
                        } else {
                            rebuild_errors += 1;
                        }
                    }
                    Err(e) => {
                        rebuild_errors += 1;
                        if samples.len() < 20 {
                            samples.push(format!("rebuild write {name}: {e}"));
                        }
                    }
                },
                Err(e) => {
                    rebuild_errors += 1;
                    if samples.len() < 20 {
                        samples.push(format!("rebuild {name}: {e}"));
                    }
                }
            }
        }
        eprintln!("{}: {classes} classes", jar.display());
    }
    eprintln!(
        "{} jars, {total} classes: {parse_errors} parse errors, {walk_errors} strict decode errors, {} preserve mismatches, {rebuilt} rebuilt, {rebuild_errors} rebuild errors",
        jars.len(),
        mismatches.len()
    );
    for s in &samples {
        eprintln!("  {s}");
    }
    for m in mismatches.iter().take(20) {
        eprintln!("  mismatch {m}");
    }
    assert!(mismatches.is_empty());
    assert_eq!(parse_errors, 0);
}
