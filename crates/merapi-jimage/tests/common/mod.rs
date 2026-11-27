use std::process::Command;

use merapi_testkit::jdk::{self, Jdk};

pub fn modular_jdks() -> Vec<Jdk> {
    let jdks: Vec<Jdk> = jdk::discover()
        .into_iter()
        .filter(|j| j.home.join("lib").join("modules").is_file())
        .collect();
    if jdks.is_empty() {
        eprintln!("skipping: no JDK with lib/modules found");
    }
    jdks
}

pub fn run(command: &mut Command) -> String {
    let output = command.output().expect("failed to run JDK tool");
    assert!(
        output.status.success(),
        "{:?} failed: {}",
        command,
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).expect("tool output is UTF-8")
}
