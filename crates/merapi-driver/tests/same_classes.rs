use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::Command;

use merapi_testkit::jdk;

fn classes(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let files = fs::read_dir(dir).unwrap().map(|entry| entry.unwrap());
    files
        .map(|file| {
            let name = file.file_name().into_string().unwrap();
            (name, fs::read(file.path()).unwrap())
        })
        .collect()
}

fn same_classes(name: &str) {
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/same_classes")
        .join(format!("{name}.java"));
    let mut jdks = jdk::discover();
    jdks.retain(|jdk| [21, 25, 27].contains(&jdk.feature));
    if jdks.is_empty() {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    }
    let mut differences = Vec::new();
    for jdk in jdks {
        for option in ["-g:none", "-g", "-parameters"] {
            let work = tempfile::tempdir().unwrap();
            let compile = |mut command: Command, out: &str| {
                let out = work.path().join(out);
                let output = command
                    .env("JAVA_HOME", &jdk.home)
                    .args(["-nowarn", option, "-d"])
                    .arg(&out)
                    .arg(&source)
                    .output()
                    .unwrap();
                let errors = String::from_utf8_lossy(&output.stderr);
                match output.status.success() {
                    true => Ok(classes(&out)),
                    false => Err(errors.replace('\r', "")),
                }
            };
            let expected = compile(Command::new(jdk.javac()), "javac");
            let mut merapi = Command::new(env!("CARGO_BIN_EXE_merapi"));
            merapi.arg("--mode=javac");
            let actual = compile(merapi, "merapi");
            let (expected, actual) = match (expected, actual) {
                (Ok(expected), Ok(actual)) => (expected, actual),
                (expected, actual) => {
                    assert_eq!(expected, actual, "JDK {}", jdk.feature);
                    continue;
                }
            };
            assert!(expected.keys().eq(actual.keys()), "JDK {}", jdk.feature);
            for (class, bytes) in &expected {
                if actual[class] != *bytes {
                    differences.push(format!("JDK {} {option} {class}", jdk.feature));
                }
            }
        }
    }
    assert!(differences.is_empty(), "{differences:#?}");
}

fn accepted(name: &str) {
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/same_classes")
        .join(format!("{name}.java"));
    let mut jdks = jdk::discover();
    jdks.retain(|jdk| [21, 25, 27].contains(&jdk.feature));
    for jdk in jdks {
        let work = tempfile::tempdir().unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
            .env("JAVA_HOME", &jdk.home)
            .args(["--mode=javac", "-d"])
            .arg(work.path())
            .arg(&source)
            .output()
            .unwrap();
        let errors = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "JDK {}: {errors}", jdk.feature);
        assert!(errors.is_empty(), "JDK {}: {errors}", jdk.feature);
        let output = Command::new(jdk.java())
            .args(["-Xverify:all", "-cp"])
            .arg(work.path())
            .arg(name)
            .output()
            .unwrap();
        assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "[] []");
    }
}

#[test]
fn lambdas_of_constructors_reach_the_outer_instance() {
    same_classes("ConstructorLambdas");
}

#[test]
fn serializable_lambdas_have_the_names_of_javac() {
    same_classes("SerializableNames");
    same_classes("GenericConstructor");
    same_classes("ThrowingConstructor");
    same_classes("CapturedTypeVariable");
    same_classes("CapturedInAnonymous");
}

#[test]
fn serializable_lambdas_are_named_after_the_final_numbers_of_classes() {
    same_classes("RenumberedCaptures");
}

#[test]
fn constructors_of_local_classes_keep_their_annotations() {
    same_classes("ConstructorAnnotations");
}

#[test]
fn outer_instances_have_the_names_of_javac() {
    same_classes("OuterInstanceNames");
}

#[test]
fn arguments_of_nested_calls_have_the_casts_of_javac() {
    same_classes("NestedCallCasts");
    same_classes("LambdaCallCasts");
}

#[test]
fn explicit_casts_keep_the_checks_of_javac() {
    same_classes("ExplicitCasts");
    same_classes("IntersectionCasts");
}

#[test]
fn receivers_with_several_bounds_are_cast_to_the_declaring_class() {
    same_classes("BoundedReceivers");
}

#[test]
fn receivers_of_constructors_keep_their_annotations() {
    same_classes("ReceiverAnnotations");
}

#[test]
fn classes_in_the_lambdas_of_a_prologue_do_not_capture_this() {
    same_classes("PrologueClasses");
}

#[test]
fn functional_arguments_have_no_cast() {
    same_classes("FunctionalArguments");
}

#[test]
fn equivalent_inherited_methods_are_chosen_like_javac() {
    same_classes("InheritedByBounds");
    for name in [
        "MergedAbstracts",
        "DefaultsAndAbstracts",
        "CovariantAbstract",
        "CovariantDispatch",
        "RepeatedInterface",
        "Inherited0064",
        "Inherited0118",
        "Inherited1086",
        "Inherited1384",
    ] {
        same_classes(name);
    }
}

#[test]
fn references_to_equivalent_inherited_methods_are_chosen_like_javac() {
    for name in [
        "InheritedReferences",
        "References1283",
        "References0043",
        "ReferencesToDefaults",
        "ReferencesToCovariant",
        "References0089",
        "References0184",
        "ExactReferences",
        "SerializedReferences",
    ] {
        same_classes(name);
    }
}

#[test]
fn merged_methods_throw_the_common_exceptions() {
    accepted("CommonExceptions");
}

#[test]
fn methods_with_narrower_parameters_are_not_merged() {
    same_classes("NarrowerParameters");
}
