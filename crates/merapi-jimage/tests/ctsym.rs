mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::Command;

use merapi_jimage::{CtSym, Error, Layout, Platform};
use merapi_testkit::jdk::Jdk;

use common::{modular_jdks, run};

#[derive(Default, Debug)]
struct Reference {
    supported: Vec<u32>,
    modules: BTreeMap<u32, BTreeSet<String>>,
    classes: BTreeMap<u32, BTreeSet<String>>,
}

fn javac_reference(jdk: &Jdk, releases: &[u32]) -> Reference {
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("java")
        .join("ListPlatform.java");
    let out = run(Command::new(jdk.java())
        .arg("-XX:-UsePerfData")
        .arg("--add-exports")
        .arg("jdk.compiler/com.sun.tools.javac.platform=ALL-UNNAMED")
        .arg(source)
        .args(releases.iter().map(u32::to_string)));
    let mut reference = Reference::default();
    let mut release = 0;
    for line in out.lines() {
        let (kind, value) = line.split_once(' ').unwrap_or((line, ""));
        match kind {
            "supported" => {
                reference.supported = value.split(' ').map(|v| v.parse().unwrap()).collect();
            }
            "release" => {
                release = value.parse().unwrap();
                reference.modules.entry(release).or_default();
                reference.classes.entry(release).or_default();
            }
            "module" => {
                reference
                    .modules
                    .get_mut(&release)
                    .unwrap()
                    .insert(value.to_string());
            }
            "class" if value != "module-info" => {
                reference
                    .classes
                    .get_mut(&release)
                    .unwrap()
                    .insert(value.to_string());
            }
            _ => {}
        }
    }
    reference
}

fn dotted(internal: &str) -> String {
    internal.replace('/', ".")
}

fn merapi_classes(platform: &Platform, module: Option<&str>) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for package in platform.packages().unwrap() {
        for class in platform.classes(module, &package).unwrap() {
            out.insert(dotted(&class));
        }
    }
    out
}

fn ct_sym(jdk: &Jdk) -> Option<CtSym> {
    let path = jdk.home.join("lib").join("ct.sym");
    path.is_file().then(|| CtSym::open(path).unwrap())
}

#[test]
fn releases_match_javac() {
    for jdk in modular_jdks() {
        let Some(ctsym) = ct_sym(&jdk) else {
            eprintln!("JDK {}: no ct.sym, skipping", jdk.feature);
            continue;
        };
        let supported = Platform::supported_releases(&jdk.home).unwrap();
        let reference = javac_reference(&jdk, &supported);
        assert_eq!(supported, reference.supported, "JDK {}", jdk.feature);
        let legacy = ctsym.layout().unwrap() == Layout::Legacy;
        for &release in &supported {
            let platform = Platform::release(&jdk.home, release).unwrap();
            assert_eq!(platform.release_number(), Some(release));
            let expected = &reference.classes[&release];
            let actual = if release < 9 {
                assert!(!platform.is_modular());
                assert!(platform.modules().unwrap().is_empty());
                merapi_classes(&platform, None)
            } else {
                let modules: BTreeSet<String> = platform.modules().unwrap().into_iter().collect();
                assert_eq!(
                    &modules, &reference.modules[&release],
                    "JDK {} --release {release}: modules",
                    jdk.feature
                );
                if legacy && platform.image().is_none() {
                    merapi_classes(&platform, None)
                } else {
                    merapi_classes(&platform, Some("java.base"))
                }
            };
            let missing: Vec<_> = expected.difference(&actual).take(5).collect();
            let extra: Vec<_> = actual.difference(expected).take(5).collect();
            assert!(
                missing.is_empty() && extra.is_empty(),
                "JDK {} --release {release}: missing {missing:?}, extra {extra:?}",
                jdk.feature
            );
            let object = platform.find_class("java/lang/Object").unwrap().unwrap();
            assert_eq!(&object.bytes[..4], &[0xCA, 0xFE, 0xBA, 0xBE]);
            if release >= 9 {
                assert_eq!(object.module.as_deref(), Some("java.base"));
                let bytes = platform
                    .class("java.base", "java/lang/Object")
                    .unwrap()
                    .unwrap();
                assert_eq!(bytes, object.bytes);
                let info = platform.module_info("java.base").unwrap().unwrap();
                assert_eq!(&info[..4], &[0xCA, 0xFE, 0xBA, 0xBE]);
                assert_eq!(
                    platform.package_modules("java/lang").unwrap(),
                    vec!["java.base".to_string()]
                );
            } else {
                assert!(object.module.is_none());
                assert!(
                    platform
                        .class("java.base", "java/lang/Object")
                        .unwrap()
                        .is_none()
                );
            }
            assert!(
                platform
                    .find_class("java/lang/NoSuchClass")
                    .unwrap()
                    .is_none()
            );
            eprintln!(
                "JDK {} --release {release}: {} java.base classes ({})",
                jdk.feature,
                actual.len(),
                if platform.image().is_some() {
                    "jimage"
                } else {
                    "ct.sym"
                }
            );
        }
    }
}

#[test]
fn release_differences_are_visible() {
    for jdk in modular_jdks() {
        let supported = match Platform::supported_releases(&jdk.home) {
            Ok(s) => s,
            Err(_) => continue,
        };
        if supported.contains(&8) && supported.contains(&17) {
            let eight = Platform::release(&jdk.home, 8).unwrap();
            let seventeen = Platform::release(&jdk.home, 17).unwrap();
            assert!(eight.find_class("java/lang/Record").unwrap().is_none());
            assert!(seventeen.find_class("java/lang/Record").unwrap().is_some());
            assert!(eight.find_class("java/lang/Module").unwrap().is_none());
        }
    }
}

#[test]
fn unsupported_release_is_rejected() {
    for jdk in modular_jdks() {
        if ct_sym(&jdk).is_none() {
            continue;
        }
        match Platform::release(&jdk.home, 5) {
            Err(Error::UnsupportedRelease { release, supported }) => {
                assert_eq!(release, 5);
                assert!(supported.contains(&jdk.feature));
            }
            other => panic!("JDK {}: {other:?}", jdk.feature),
        }
        assert!(Platform::release(&jdk.home, jdk.feature + 1).is_err());
    }
}
