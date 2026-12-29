use std::path::PathBuf;

use merapi_span::Symbol;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccessKind {
    Accessible,
    Discouraged,
    Forbidden,
    ForbiddenUnlessBetter,
}

#[derive(Clone, Debug)]
pub struct AccessRules {
    pub entry: Symbol,
    pub rules: Vec<(AccessKind, String)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchKind {
    Platform,
    Classes,
    LinkedClasses,
    Sources,
}

#[derive(Clone, Debug)]
pub struct SearchEntry {
    pub path: PathBuf,
    pub kind: SearchKind,
    pub rules: Option<AccessRules>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AccessRestriction {
    pub kind: AccessKind,
    pub entry: Symbol,
}

impl AccessRules {
    pub fn violated(&self, name: &str) -> Option<AccessRestriction> {
        let mut rules = self.rules.iter();
        let (kind, _) = rules.find(|(_, pattern)| path_match(pattern, name))?;
        (*kind != AccessKind::Accessible).then_some(AccessRestriction {
            kind: *kind,
            entry: self.entry,
        })
    }
}

impl AccessRestriction {
    pub(crate) fn rank(self) -> u8 {
        match self.kind {
            AccessKind::Accessible => 0,
            AccessKind::Discouraged => 1,
            AccessKind::Forbidden | AccessKind::ForbiddenUnlessBetter => 2,
        }
    }
}

fn path_match(pattern: &str, path: &str) -> bool {
    let Some(pattern) = (match pattern.strip_prefix('/') {
        Some(rest) => path.starts_with('/').then_some(rest),
        None => (!path.starts_with('/')).then_some(pattern),
    }) else {
        return false;
    };
    let path = path.strip_prefix('/').unwrap_or(path);
    let mut segments: Vec<&str> = pattern.split('/').collect();
    if segments.len() > 1 && segments.last() == Some(&"") {
        segments.pop();
        segments.push("**");
    }
    let names: Vec<&str> = path.split('/').collect();
    segments_match(&segments, &names)
}

fn segments_match(segments: &[&str], names: &[&str]) -> bool {
    let (mut s, mut n, mut restart) = (0, 0, None);
    while n < names.len() {
        match segments.get(s) {
            Some(&"**") => {
                s += 1;
                restart = Some((s, n));
                continue;
            }
            Some(segment) if name_match(segment.as_bytes(), names[n].as_bytes()) => {
                s += 1;
                n += 1;
                continue;
            }
            _ => {}
        }
        let Some((segment, name)) = restart.as_mut() else {
            return false;
        };
        *name += 1;
        (s, n) = (*segment, *name);
    }
    segments[s..].iter().all(|segment| *segment == "**")
}

fn name_match(pattern: &[u8], name: &[u8]) -> bool {
    let (mut p, mut n, mut restart) = (0, 0, None);
    while n < name.len() {
        match pattern.get(p) {
            Some(b'*') => {
                p += 1;
                restart = Some((p, n));
                continue;
            }
            Some(c) if *c == name[n] || *c == b'?' => {
                p += 1;
                n += 1;
                continue;
            }
            _ => {}
        }
        let Some((pattern, name)) = restart.as_mut() else {
            return false;
        };
        *name += 1;
        (p, n) = (*pattern, *name);
    }
    pattern[p..].iter().all(|c| *c == b'*')
}

#[cfg(test)]
mod tests {
    use super::path_match;

    #[test]
    fn patterns_match_paths_like_ecj() {
        for (pattern, path, expected) in [
            ("**", "a/B", true),
            ("**/*", "a/b/C", true),
            ("**/*", "C", true),
            ("a/*", "a/B", true),
            ("a/*", "a/b/C", false),
            ("a/**", "a/b/C", true),
            ("a/", "a/b/C", true),
            ("a/B", "a/B$C", false),
            ("a/B*", "a/B$C", true),
            ("a/?", "a/B", true),
            ("**/internal/**", "a/internal/b/C", true),
            ("**/internal/**", "a/b/C", false),
            ("**/internal/*", "a/internal/b/C", false),
            ("a/**/C", "a/C", true),
            ("a/**/C", "a/b/c/C", true),
            ("/a/**", "a/B", false),
            ("*", "a/B", false),
            ("A/**", "a/B", false),
        ] {
            assert_eq!(path_match(pattern, path), expected, "{pattern} {path}");
        }
    }
}
