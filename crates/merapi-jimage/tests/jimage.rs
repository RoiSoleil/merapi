mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use merapi_jimage::{JImage, LocationKind, Platform};
use merapi_testkit::jdk::Jdk;

use common::{modular_jdks, run};

fn jimage_list(jdk: &Jdk, image: &Path) -> BTreeMap<String, BTreeSet<String>> {
    let out = run(Command::new(jdk.tool("jimage")).arg("list").arg(image));
    let mut modules: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut current = None;
    for line in out.lines() {
        if let Some(module) = line.strip_prefix("Module: ") {
            current = Some(module.trim().to_string());
            modules.entry(module.trim().to_string()).or_default();
        } else if let (Some(module), Some(entry)) = (&current, line.strip_prefix("    ")) {
            modules
                .get_mut(module)
                .unwrap()
                .insert(entry.trim().to_string());
        }
    }
    modules
}

#[test]
fn reads_object_class() {
    for jdk in modular_jdks() {
        let platform = Platform::current(&jdk.home).unwrap();
        let modules = platform.modules().unwrap();
        assert!(
            modules.iter().any(|m| m == "java.base"),
            "JDK {}",
            jdk.feature
        );
        assert!(
            modules.iter().any(|m| m == "java.sql"),
            "JDK {}",
            jdk.feature
        );
        let object = platform
            .class("java.base", "java/lang/Object")
            .unwrap()
            .unwrap();
        assert_eq!(&object[..4], &[0xCA, 0xFE, 0xBA, 0xBE]);
        let found = platform.find_class("java/lang/Object").unwrap().unwrap();
        assert_eq!(found.module.as_deref(), Some("java.base"));
        assert_eq!(found.bytes, object);
        assert!(
            platform
                .class("java.sql", "java/lang/Object")
                .unwrap()
                .is_none()
        );
        assert!(
            platform
                .find_class("java/lang/NoSuchClass")
                .unwrap()
                .is_none()
        );
        assert!(platform.find_class("no/such/Package").unwrap().is_none());
        assert_eq!(
            platform.package_modules("java/lang").unwrap(),
            vec!["java.base".to_string()]
        );
        assert_eq!(
            platform.package_modules("java/sql").unwrap(),
            vec!["java.sql".to_string()]
        );
        let info = platform.module_info("java.base").unwrap().unwrap();
        assert_eq!(&info[..4], &[0xCA, 0xFE, 0xBA, 0xBE]);
        let entry = platform.find_class("java/util/Map$Entry").unwrap().unwrap();
        assert_eq!(&entry.bytes[..4], &[0xCA, 0xFE, 0xBA, 0xBE]);
    }
}

#[test]
fn matches_jimage_extract() {
    for jdk in modular_jdks() {
        let image_path = jdk.home.join("lib").join("modules");
        let dir = tempfile::tempdir().unwrap();
        run(Command::new(jdk.tool("jimage"))
            .arg("extract")
            .arg(format!("--dir={}", dir.path().display()))
            .arg("--include")
            .arg("regex:/java\\.(base/java/lang|sql/java/sql)/[^/]*\\.class")
            .arg(&image_path));
        let platform = Platform::current(&jdk.home).unwrap();
        let mut compared = 0;
        for (module, package) in [("java.base", "java/lang"), ("java.sql", "java/sql")] {
            let extracted = dir.path().join(module).join(package);
            let mut expected: Vec<String> = std::fs::read_dir(&extracted)
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .filter_map(|n| n.strip_suffix(".class").map(|s| format!("{package}/{s}")))
                .collect();
            expected.sort();
            let listed = platform.classes(Some(module), package).unwrap();
            assert_eq!(listed, expected, "JDK {} {module} {package}", jdk.feature);
            assert_eq!(platform.classes(None, package).unwrap(), expected);
            for name in &listed {
                let simple = name.rsplit('/').next().unwrap();
                let bytes = std::fs::read(extracted.join(format!("{simple}.class"))).unwrap();
                let mine = platform.class(module, name).unwrap().unwrap();
                assert_eq!(&*mine, &bytes[..], "JDK {} {name}", jdk.feature);
                compared += 1;
            }
        }
        assert!(
            compared > 100,
            "JDK {}: only {compared} classes",
            jdk.feature
        );
    }
}

#[test]
fn matches_jimage_list() {
    for jdk in modular_jdks() {
        let image_path = jdk.home.join("lib").join("modules");
        let expected = jimage_list(&jdk, &image_path);
        let image = JImage::open(&image_path).unwrap();
        let mut modules: Vec<String> = image
            .modules()
            .unwrap()
            .into_iter()
            .map(|m| m.into_owned())
            .collect();
        modules.sort();
        assert_eq!(
            modules,
            expected.keys().cloned().collect::<Vec<_>>(),
            "JDK {}",
            jdk.feature
        );
        let mut by_module: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let mut class_count = 0;
        for location in image.entries() {
            let location = location.unwrap();
            if location.kind().unwrap() != LocationKind::Resource {
                continue;
            }
            let module = location.module().unwrap().into_owned();
            let full = location.full_name(false);
            let path = full[module.len() + 2..].to_string();
            if location.extension().unwrap() == "class" {
                class_count += 1;
            }
            let found = image.find(&full).unwrap().unwrap();
            assert_eq!(found.full_name(false), full);
            by_module.entry(module).or_default().insert(path);
        }
        assert_eq!(by_module, expected, "JDK {}", jdk.feature);
        let expected_classes: usize = expected
            .values()
            .map(|entries| entries.iter().filter(|e| e.ends_with(".class")).count())
            .sum();
        assert_eq!(class_count, expected_classes);
        assert!(class_count > 15_000, "JDK {}: {class_count}", jdk.feature);
        let walked: BTreeSet<String> = image
            .module_resources("java.base")
            .unwrap()
            .into_iter()
            .collect();
        let visible: BTreeSet<String> = expected["java.base"]
            .iter()
            .filter(|e| !e.starts_with("META-INF/preview/"))
            .cloned()
            .collect();
        assert_eq!(walked, visible, "JDK {}", jdk.feature);
        eprintln!(
            "JDK {}: jimage {}.{}, {} modules, {class_count} classes",
            jdk.feature,
            image.header().major_version,
            image.header().minor_version,
            modules.len()
        );
    }
}

#[test]
fn packages_cover_all_classes() {
    for jdk in modular_jdks() {
        let platform = Platform::current(&jdk.home).unwrap();
        let image = platform.image().unwrap();
        let mut expected = 0;
        for location in image.entries() {
            let location = location.unwrap();
            if location.kind().unwrap() == LocationKind::Resource
                && location.extension().unwrap() == "class"
                && location.base().unwrap() != "module-info"
                && !location.parent().unwrap().starts_with("META-INF/")
                && location.parent().unwrap() != "META-INF"
            {
                expected += 1;
            }
        }
        let mut listed = 0;
        for package in platform.packages().unwrap() {
            assert!(!package.contains('.'), "{package}");
            listed += platform.classes(None, &package).unwrap().len();
        }
        assert_eq!(listed, expected, "JDK {}", jdk.feature);
    }
}

fn jlink(jdk: &Jdk, options: &[&str]) -> Option<PathBuf> {
    let mut hasher = std::hash::DefaultHasher::new();
    std::hash::Hash::hash(&jdk.home, &mut hasher);
    std::hash::Hash::hash(&jdk.version, &mut hasher);
    std::hash::Hash::hash(options, &mut hasher);
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("jlink")
        .join(format!(
            "{}-{:016x}",
            jdk.feature,
            std::hash::Hasher::finish(&hasher)
        ));
    if out.join("merapi-complete").is_file() {
        return Some(out);
    }
    let parent = out.parent()?;
    std::fs::create_dir_all(parent).ok()?;
    let staging = tempfile::tempdir_in(parent).ok()?;
    let image = staging.path().join("image");
    let mut command = Command::new(jdk.tool("jlink"));
    command
        .args(["--add-modules", "java.base,java.sql"])
        .args(options)
        .arg("--output")
        .arg(&image);
    if !command.output().is_ok_and(|o| o.status.success()) {
        return None;
    }
    std::fs::write(image.join("merapi-complete"), b"").ok()?;
    for attempt in 0..3 {
        if std::fs::rename(&image, &out).is_ok() || out.join("merapi-complete").is_file() {
            return Some(out);
        }
        let _ = std::fs::rename(&out, staging.path().join(format!("stale-{attempt}")));
    }
    out.join("merapi-complete").is_file().then_some(out)
}

fn compare_with_system(jdk: &Jdk, image_path: &Path) -> usize {
    let compressed = JImage::open(image_path).unwrap();
    let count = compressed
        .entries()
        .filter_map(Result::ok)
        .filter(|l| l.compressed_size() != 0)
        .count();
    let system = Platform::current(&jdk.home).unwrap();
    for (module, package) in [("java.base", "java/lang"), ("java.sql", "java/sql")] {
        let names = system.classes(Some(module), package).unwrap();
        for name in names {
            let location = compressed
                .find_resource(module, &format!("{name}.class"))
                .unwrap()
                .unwrap();
            let bytes = compressed.read(&location).unwrap();
            let original = system.class(module, &name).unwrap().unwrap();
            assert_eq!(bytes, original, "JDK {} {name}", jdk.feature);
        }
    }
    count
}

#[test]
fn decompresses_jlink_images() {
    let jdks = modular_jdks();
    let results: Vec<(bool, bool)> = std::thread::scope(|scope| {
        let handles: Vec<_> = jdks
            .iter()
            .map(|jdk| {
                scope.spawn(move || {
                    let mut zip = false;
                    let mut sharing = false;
                    if let Some(zipped) =
                        jlink(jdk, &["--compress=zip-6"]).or_else(|| jlink(jdk, &["--compress=2"]))
                    {
                        let count = compare_with_system(jdk, &zipped.join("lib").join("modules"));
                        assert!(count > 0, "JDK {}: no compressed resource", jdk.feature);
                        zip = true;
                    }
                    if jdk.feature < 21
                        && let Some(shared) = jlink(jdk, &["--compress=1"])
                    {
                        let count = compare_with_system(jdk, &shared.join("lib").join("modules"));
                        assert!(count > 0, "JDK {}: no shared resource", jdk.feature);
                        sharing = true;
                    }
                    (zip, sharing)
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let zip = results.iter().any(|r| r.0);
    let sharing = results.iter().any(|r| r.1);
    if !modular_jdks().is_empty() {
        assert!(zip, "no JDK could build a zip-compressed image");
    }
    eprintln!("zip tested: {zip}, string sharing tested: {sharing}");
}

#[test]
fn rejects_bad_files() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("modules");
    std::fs::write(&path, b"not an image at all, definitely not").unwrap();
    assert!(JImage::open(&path).is_err());
    std::fs::write(&path, b"").unwrap();
    assert!(JImage::open(&path).is_err());
    assert!(JImage::open(dir.path().join("missing")).is_err());
    assert!(Platform::current(dir.path()).is_err());
}

#[test]
fn platform_is_send_sync_clone() {
    fn check<T: Send + Sync + Clone>() {}
    check::<Platform>();
    for jdk in modular_jdks().into_iter().take(1) {
        let platform = Platform::current(&jdk.home).unwrap();
        let threads: Vec<_> = (0..4)
            .map(|_| {
                let p = platform.clone();
                std::thread::spawn(move || p.find_class("java/lang/String").unwrap().is_some())
            })
            .collect();
        for t in threads {
            assert!(t.join().unwrap());
        }
    }
}
