use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Jdk {
    pub home: PathBuf,
    pub version: String,
    pub feature: u32,
}

impl Jdk {
    pub fn from_home(home: &Path) -> Option<Jdk> {
        let release = std::fs::read_to_string(home.join("release")).ok()?;
        let version = release.lines().find_map(|line| {
            line.strip_prefix("JAVA_VERSION=")
                .map(|value| value.trim_matches('"').to_string())
        })?;
        let feature = parse_feature(&version)?;
        if !home.join("bin").join(exe("javac")).is_file() {
            return None;
        }
        Some(Jdk {
            home: home.to_path_buf(),
            version,
            feature,
        })
    }

    pub fn tool(&self, name: &str) -> PathBuf {
        self.home.join("bin").join(exe(name))
    }

    pub fn javac(&self) -> PathBuf {
        self.tool("javac")
    }

    pub fn java(&self) -> PathBuf {
        self.tool("java")
    }

    pub fn javap(&self) -> PathBuf {
        self.tool("javap")
    }
}

fn exe(name: &str) -> String {
    if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    }
}

fn parse_feature(version: &str) -> Option<u32> {
    let mut parts = version.split(['.', '_', '-', '+']);
    let first: u32 = parts.next()?.parse().ok()?;
    if first == 1 {
        parts.next()?.parse().ok()
    } else {
        Some(first)
    }
}

fn candidate_roots() -> Vec<PathBuf> {
    let mut roots = vec![
        PathBuf::from("/usr/lib/jvm"),
        PathBuf::from("/Library/Java/JavaVirtualMachines"),
        PathBuf::from("C:\\Program Files\\Java"),
        PathBuf::from("C:\\Program Files\\Eclipse Adoptium"),
    ];
    if let Some(home) = std::env::var_os("HOME") {
        roots.push(PathBuf::from(&home).join(".sdkman/candidates/java"));
        roots.push(PathBuf::from(&home).join(".jdks"));
    }
    roots
}

pub fn discover() -> Vec<Jdk> {
    let mut homes: Vec<PathBuf> = Vec::new();
    for (key, value) in std::env::vars_os() {
        let key = key.to_string_lossy();
        if key == "JAVA_HOME"
            || (key.starts_with("JAVA_HOME_") && !key.ends_with("_ARM64"))
            || key.starts_with("MERAPI_JDK_")
        {
            homes.push(PathBuf::from(value));
        }
    }
    for root in candidate_roots() {
        let Ok(entries) = std::fs::read_dir(&root) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            homes.push(path.join("Contents/Home"));
            homes.push(path);
        }
    }
    let mut jdks: Vec<Jdk> = Vec::new();
    for home in homes {
        let Some(jdk) = Jdk::from_home(&home) else {
            continue;
        };
        let canonical = std::fs::canonicalize(&jdk.home).unwrap_or(jdk.home.clone());
        if jdks.iter().any(|known| {
            std::fs::canonicalize(&known.home).unwrap_or(known.home.clone()) == canonical
        }) {
            continue;
        }
        jdks.push(jdk);
    }
    jdks.sort_by(|a, b| a.feature.cmp(&b.feature).then_with(|| a.home.cmp(&b.home)));
    jdks
}

pub fn latest() -> Option<Jdk> {
    if let Some(home) = std::env::var_os("MERAPI_ORACLE_JDK") {
        let jdk = Jdk::from_home(Path::new(&home));
        assert!(jdk.is_some(), "MERAPI_ORACLE_JDK={home:?} is not a JDK");
        return jdk;
    }
    discover().into_iter().max_by_key(|jdk| jdk.feature)
}

#[cfg(test)]
mod tests {
    use super::parse_feature;

    #[test]
    fn feature_versions() {
        assert_eq!(parse_feature("27.0.1.1"), Some(27));
        assert_eq!(parse_feature("1.8.0_402"), Some(8));
        assert_eq!(parse_feature("21"), Some(21));
        assert_eq!(parse_feature("25-ea"), Some(25));
    }
}
