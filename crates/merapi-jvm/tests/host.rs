use std::path::Path;

use merapi_jvm::{DiagnosticKind, HostRequest, HostStatus, VmConfig};

fn jdk() -> Option<merapi_testkit::Jdk> {
    merapi_testkit::jdk::latest().filter(|j| j.feature >= 21)
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

fn path(p: &Path) -> String {
    p.display().to_string()
}

#[test]
fn processing_rounds_in_the_host() {
    let Some(jdk) = jdk() else {
        return;
    };
    assert!(merapi_jvm::bridge_available());
    let dir = tempfile::tempdir().unwrap();
    let processors = merapi_testkit::processors::build(&jdk, dir.path());
    let src = dir.path().join("src");
    std::fs::create_dir_all(src.join("p")).unwrap();
    let a = src.join("p").join("A.java");
    std::fs::write(
        &a,
        "package p;\n@org.merapi.testproc.Gen\npublic class A { String s = AGen.hello(); }\n",
    )
    .unwrap();
    let b = src.join("p").join("B.java");
    std::fs::write(&b, "package p;\n@org.merapi.testproc.Gen\nclass B {}\n").unwrap();
    let config = VmConfig {
        java_home: jdk.home.clone(),
        options: Vec::new(),
        dump_archive: None,
    };
    let gen_dir = dir.path().join("gen");
    let out = dir.path().join("out");
    let mut options = vec![
        "-processorpath".to_string(),
        path(&processors),
        "-cp".to_string(),
        path(&processors),
        "-s".to_string(),
        path(&gen_dir),
        "-d".to_string(),
        path(&out),
    ];
    options.extend(strings(&[
        "-proc:only",
        "-Agen.note=hello note",
        "-Agen.warn=B",
    ]));
    let result = merapi_jvm::process(
        &config,
        HostRequest {
            options: options.clone(),
            files: vec![path(&a), path(&b)],
            class_names: Vec::new(),
        },
    )
    .unwrap();
    assert_eq!(result.status, HostStatus::Ok, "{result:?}");
    let mut sources = result.sources.clone();
    sources.sort();
    assert_eq!(
        sources,
        vec![
            gen_dir.join("p").join("AGen.java"),
            gen_dir.join("p").join("BGen.java")
        ]
    );
    assert_eq!(result.resources, vec![out.join("META-INF").join("gen.txt")]);
    let note = result
        .diagnostics
        .iter()
        .find(|d| d.code == "compiler.note.proc.messager")
        .expect("note");
    assert_eq!(note.kind, DiagnosticKind::Note);
    assert_eq!(note.message, "hello note");
    let warning = result
        .diagnostics
        .iter()
        .find(|d| d.code == "compiler.warn.proc.messager")
        .expect("warning");
    assert_eq!(warning.path.as_deref(), Some(b.as_path()));
    assert_eq!(warning.line, Some(3));

    options.push("-Agen.error=A".to_string());
    let rejected = merapi_jvm::process(
        &config,
        HostRequest {
            options: options.clone(),
            files: vec![path(&a), path(&b)],
            class_names: Vec::new(),
        },
    )
    .unwrap();
    assert_eq!(rejected.status, HostStatus::Error);
    assert!(
        rejected
            .diagnostics
            .iter()
            .any(|d| d.kind == DiagnosticKind::Error && d.message == "rejected A")
    );

    options.push("-Agen.throw".to_string());
    let thrown = merapi_jvm::process(
        &config,
        HostRequest {
            options,
            files: vec![path(&b)],
            class_names: Vec::new(),
        },
    )
    .unwrap();
    assert_eq!(thrown.status, HostStatus::SysErr);
    assert!(
        thrown
            .output
            .contains("An annotation processor threw an uncaught exception.")
    );
    assert!(thrown.output.contains("gen.throw requested"));

    let other = VmConfig {
        java_home: jdk.home.clone(),
        options: strings(&["-Xmx64m"]),
        dump_archive: None,
    };
    let refused = merapi_jvm::process(&other, HostRequest::default());
    assert_eq!(refused.unwrap_err(), merapi_jvm::JvmError::Reconfigured);
}
