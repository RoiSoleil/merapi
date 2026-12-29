use std::borrow::Cow;
use std::path::Path;

pub const LINE_SEPARATOR: &str = if cfg!(windows) { "\r\n" } else { "\n" };

pub fn with_line_separator<'a>(text: &'a str, separator: &str) -> Cow<'a, str> {
    if separator == "\n" || !text.contains('\n') {
        Cow::Borrowed(text)
    } else {
        Cow::Owned(text.replace('\n', separator))
    }
}

pub fn without_line_separator<'a>(text: &'a str, separator: &str) -> Cow<'a, str> {
    if separator == "\n" || !text.contains(separator) {
        Cow::Borrowed(text)
    } else {
        Cow::Owned(text.replace(separator, "\n"))
    }
}

pub fn platform_lines(text: &str) -> Cow<'_, str> {
    with_line_separator(text, LINE_SEPARATOR)
}

pub fn display_path(path: &Path) -> String {
    if let Some(found) = merapi_span::archived::split(path) {
        return format!("{}(/{})", display_path(found.archive), found.entry);
    }
    let lossy = path.to_string_lossy();
    let text = crate::names::sanitize(&lossy);
    if cfg!(windows) {
        windows_path_string(&text)
    } else {
        text.into_owned()
    }
}

pub fn display_path_str(path: &str) -> String {
    display_path(Path::new(path))
}

fn is_slash(c: char) -> bool {
    c == '\\' || c == '/'
}

fn windows_root(input: &str) -> Option<(String, usize)> {
    let chars: Vec<char> = input.chars().take(3).collect();
    match chars.as_slice() {
        [a, b, ..] if is_slash(*a) && is_slash(*b) => {
            let rest = &input[2..];
            let rest = rest.trim_start_matches(is_slash);
            let host_end = rest.find(is_slash)?;
            let host = &rest[..host_end];
            let after_host = rest[host_end..].trim_start_matches(is_slash);
            let share_end = after_host.find(is_slash).unwrap_or(after_host.len());
            let share = &after_host[..share_end];
            if host.is_empty() || share.is_empty() {
                return None;
            }
            let off = input.len() - (after_host.len() - share_end);
            Some((format!("\\\\{host}\\{share}\\"), off))
        }
        [letter, ':', third] if letter.is_ascii_alphabetic() && is_slash(*third) => {
            Some((format!("{letter}:\\"), 3))
        }
        [letter, ':', ..] if letter.is_ascii_alphabetic() => Some((format!("{letter}:"), 2)),
        [first, ..] if is_slash(*first) => Some(("\\".to_string(), 0)),
        _ => Some((String::new(), 0)),
    }
}

pub fn windows_path_string(input: &str) -> String {
    let input = match input.strip_prefix("\\\\?\\") {
        Some(rest) => match rest.strip_prefix("UNC\\") {
            Some(unc) => Cow::Owned(format!("\\\\{unc}")),
            None => Cow::Borrowed(rest),
        },
        None => Cow::Borrowed(input),
    };
    if let Some((jar, entry)) = input.rsplit_once('(')
        && entry.starts_with(['/', '\\'])
        && entry.ends_with(')')
        && !entry[..entry.len() - 1].contains(')')
    {
        return format!(
            "{}({})",
            windows_path_string(jar),
            entry[..entry.len() - 1].replace('\\', "/")
        );
    }
    let Some((mut out, off)) = windows_root(&input) else {
        return input.replace('/', "\\");
    };
    let segments: Vec<&str> = input[off..]
        .split(is_slash)
        .filter(|segment| !segment.is_empty())
        .collect();
    out.push_str(&segments.join("\\"));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_separator_replaces_every_newline() {
        assert_eq!(
            with_line_separator("a\nb\r\n\n", "\r\n"),
            "a\r\nb\r\r\n\r\n"
        );
        assert_eq!(with_line_separator("a\nb\n", "\n"), "a\nb\n");
        assert!(matches!(
            with_line_separator("a\nb", "\n"),
            Cow::Borrowed(_)
        ));
    }

    #[test]
    fn host_output_round_trips_through_the_separator() {
        let javac = "a\r\nb\r\r\n";
        let lines = without_line_separator(javac, "\r\n");
        assert_eq!(lines, "a\nb\r\n");
        assert_eq!(with_line_separator(&lines, "\r\n"), javac);
        assert!(matches!(
            without_line_separator("a\r\n", "\n"),
            Cow::Borrowed("a\r\n")
        ));
    }

    #[test]
    fn windows_paths_use_backslashes_like_java_path_to_string() {
        assert_eq!(windows_path_string("p/H.java"), "p\\H.java");
        assert_eq!(windows_path_string("p//q\\\\H.java"), "p\\q\\H.java");
        assert_eq!(windows_path_string("out/h/"), "out\\h");
        assert_eq!(windows_path_string("/tmp/x"), "\\tmp\\x");
        assert_eq!(windows_path_string("C:/w/p/H.java"), "C:\\w\\p\\H.java");
        assert_eq!(windows_path_string("C:\\"), "C:\\");
        assert_eq!(windows_path_string("C:p/H.java"), "C:p\\H.java");
        assert_eq!(
            windows_path_string("//server/share/p/H.java"),
            "\\\\server\\share\\p\\H.java"
        );
        assert_eq!(windows_path_string("\\\\?\\C:\\a/b"), "C:\\a\\b");
        assert_eq!(
            windows_path_string("\\\\?\\UNC\\server\\share\\a"),
            "\\\\server\\share\\a"
        );
        assert_eq!(windows_path_string("H.java"), "H.java");
        assert_eq!(windows_path_string(""), "");
        assert_eq!(
            windows_path_string("lib.jar(/q/Old.class)"),
            "lib.jar(/q/Old.class)"
        );
        assert_eq!(
            windows_path_string("C:/work/lib.jar(/p/C.class)"),
            "C:\\work\\lib.jar(/p/C.class)"
        );
        assert_eq!(
            windows_path_string("C:\\work\\lib.jar(\\p\\C.class)"),
            "C:\\work\\lib.jar(/p/C.class)"
        );
        assert_eq!(windows_path_string("dir(1)/H.java"), "dir(1)\\H.java");
        assert_eq!(windows_path_string("a(/b)/H.java"), "a(\\b)\\H.java");
    }

    #[cfg(not(windows))]
    #[test]
    fn unix_paths_are_shown_as_given() {
        assert_eq!(display_path(Path::new("p//H.java")), "p//H.java");
        assert_eq!(LINE_SEPARATOR, "\n");
    }
}
