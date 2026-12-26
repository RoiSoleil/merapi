use merapi_check::lint::{self, LintSet};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Custom {
    plain: bool,
    all: bool,
    none: bool,
    enabled: LintSet,
    disabled: LintSet,
}

impl Custom {
    fn record(&mut self, list: &str) {
        for item in list.split(',').filter(|i| !i.is_empty()) {
            match item {
                "all" => self.all = true,
                "none" => self.none = true,
                _ => match item.strip_prefix('-') {
                    Some(off) => self.disabled |= lint::category_bit(off),
                    None => self.enabled |= lint::category_bit(item),
                },
            }
        }
    }

    fn categories(&self, absent: LintSet, present: LintSet) -> LintSet {
        let base = if self.all {
            lint::ALL
        } else if self.plain {
            present
        } else if self.none {
            0
        } else {
            absent
        };
        (base | self.enabled) & !(self.disabled & !self.enabled)
    }
}

pub fn split_choices(list: &str) -> Vec<&str> {
    if list.is_empty() {
        return vec![""];
    }
    let mut parts: Vec<&str> = Vec::new();
    for (i, part) in list.split(',').enumerate() {
        if i == 0 || !part.is_empty() {
            parts.push(part);
        }
    }
    while parts.len() > 1 && parts.last() == Some(&"") {
        parts.pop();
    }
    if parts == [""] {
        parts.clear();
    }
    parts
}

pub fn valid_choices(list: &str) -> bool {
    split_choices(list).into_iter().all(|item| {
        matches!(item, "all" | "none")
            || item
                .strip_prefix('-')
                .map_or_else(|| lint::index(item), lint::index)
                .is_some()
    })
}

fn introduced(item: &str) -> u32 {
    match item {
        "lossy-conversions" => 20,
        "output-file-clash" | "this-escape" => 21,
        "restricted" => 22,
        "dangling-doc-comments" | "incubating" => 23,
        "identity" => 25,
        _ => 0,
    }
}

pub fn invalid_for_javac(flags: &[String], javac: u32) -> Option<&String> {
    flags.iter().find(|flag| {
        if flag.starts_with("-Werror:") && javac < 26
            || *flag == "--disable-line-doc-comments" && javac < 23
        {
            return true;
        }
        let Some(list) = flag
            .strip_prefix("-Xlint:")
            .or_else(|| flag.strip_prefix("-Werror:"))
        else {
            return false;
        };
        split_choices(list)
            .into_iter()
            .any(|item| introduced(item.strip_prefix('-').unwrap_or(item)) > javac)
    })
}

const NOWARN_AS_XLINT_NONE: u32 = 24;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LintConfig {
    pub enabled: LintSet,
    pub disabled: LintSet,
    pub werror_nonlint: bool,
    pub werror: LintSet,
    pub none: bool,
}

impl LintConfig {
    pub fn new(flags: &[String], source: u32, javac: u32) -> LintConfig {
        let mut xlint = Custom::default();
        let mut werror = Custom::default();
        let mut preview = false;
        for flag in flags {
            match flag.as_str() {
                "-Xlint" => xlint.plain = true,
                "-nowarn" if javac <= NOWARN_AS_XLINT_NONE => xlint.none = true,
                "-Werror" => werror.plain = true,
                "-deprecation" => xlint.enabled |= lint::DEPRECATION,
                "-warnunchecked" => xlint.enabled |= lint::UNCHECKED,
                "--enable-preview" => preview = true,
                _ => {
                    if let Some(list) = flag.strip_prefix("-Xlint:") {
                        xlint.record(list);
                    } else if let Some(list) = flag.strip_prefix("-Werror:") {
                        werror.record(list);
                    }
                }
            }
        }
        let present = if preview {
            lint::ALL & !lint::PREVIEW
        } else {
            lint::ALL
        };
        let unknown = ["lossy-conversions", "output-file-clash", "this-escape"]
            .into_iter()
            .filter(|item| introduced(item) > javac)
            .fold(0, |bits, item| bits | lint::category_bit(item));
        LintConfig {
            enabled: xlint.categories(lint::defaults(source, preview), present) & !unknown,
            disabled: if xlint.none {
                lint::ALL
            } else {
                xlint.disabled
            },
            werror_nonlint: werror.plain || werror.all,
            werror: werror.categories(0, lint::ALL),
            none: xlint.none,
        }
    }

    pub fn emit_warnings(&self, flags: &[String], javac: u32) -> bool {
        if javac <= NOWARN_AS_XLINT_NONE {
            !self.none
        } else {
            !flags.iter().any(|f| f == "-nowarn")
        }
    }

    pub fn is_enabled(&self, bit: LintSet) -> bool {
        self.enabled & bit != 0
    }

    pub fn is_disabled(&self, bit: LintSet) -> bool {
        self.disabled & bit != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(flags: &[&str]) -> LintConfig {
        let flags: Vec<String> = flags.iter().map(|s| s.to_string()).collect();
        LintConfig::new(&flags, 27, 27)
    }

    #[test]
    fn javac_set_semantics() {
        let cast = lint::category_bit("cast");
        assert!(!config(&[]).is_enabled(cast));
        assert!(config(&[]).is_enabled(lint::REMOVAL));
        assert!(config(&["-Xlint"]).is_enabled(cast));
        assert!(config(&["-Xlint:-cast,cast"]).is_enabled(cast));
        assert!(!config(&["-Xlint:all,-cast"]).is_enabled(cast));
        assert!(config(&["-Xlint:none,all"]).is_enabled(cast));
        assert!(!config(&["-Xlint:none"]).is_enabled(lint::REMOVAL));
        assert!(config(&["-Xlint:none"]).is_disabled(lint::OPTIONS));
        assert!(config(&["-Xlint:-options"]).is_disabled(lint::OPTIONS));
        assert!(!config(&["-Xlint:options"]).is_disabled(lint::OPTIONS));
        assert!(config(&["-Xlint:options,-options"]).is_disabled(lint::OPTIONS));
        assert!(!config(&["--enable-preview"]).is_enabled(lint::PREVIEW));
        assert!(!config(&["-Xlint", "--enable-preview"]).is_enabled(lint::PREVIEW));
        assert!(config(&["-Xlint:all", "--enable-preview"]).is_enabled(lint::PREVIEW));
        assert!(config(&["-deprecation"]).is_enabled(lint::DEPRECATION));
    }

    #[test]
    fn categories_of_later_versions() {
        let flags = |list: &[&str]| -> Vec<String> { list.iter().map(|s| s.to_string()).collect() };
        for (name, since) in [("lossy-conversions", 20), ("this-escape", 21)] {
            let bit = lint::category_bit(name);
            let named = flags(&[&format!("-Xlint:{name}")]);
            for all in [flags(&["-Xlint"]), flags(&["-Xlint:all"]), named.clone()] {
                assert!(!LintConfig::new(&all, 17, 17).is_enabled(bit));
                assert!(LintConfig::new(&all, 17, since).is_enabled(bit));
            }
            assert!(invalid_for_javac(&named, 17).is_some());
            assert!(invalid_for_javac(&named, since).is_none());
        }
    }

    #[test]
    fn werror_categories() {
        let cast = lint::category_bit("cast");
        let plain = config(&["-Werror"]);
        assert!(plain.werror_nonlint && plain.werror == lint::ALL);
        let custom = config(&["-Werror:cast"]);
        assert!(!custom.werror_nonlint && custom.werror == cast);
        assert!(config(&["-Werror:all,-cast"]).werror_nonlint);
        assert_eq!(config(&[]).werror, 0);
    }

    #[test]
    fn choices() {
        assert!(valid_choices("all,-cast,synchronization"));
        assert!(valid_choices("cast,,divzero"));
        assert!(!valid_choices(""));
        assert!(!valid_choices("foo"));
        assert!(!valid_choices("-all"));
    }
}
