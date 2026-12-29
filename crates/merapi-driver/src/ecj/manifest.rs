use std::path::Path;

const HEADER: &[char] = &['C', 'l', 'a', 's', 's', '-', 'P', 'a', 't', 'h', ':'];

pub struct Manifest {
    pub valid: bool,
    pub sections: usize,
    pub files: Vec<String>,
}

pub fn read(jar: &Path) -> Option<Manifest> {
    let zip = merapi_jimage::Zip::open(jar).ok()?;
    let mut offset = None;
    zip.scan_names(|at, name| {
        if name == b"META-INF/MANIFEST.MF" {
            offset = Some(at);
        }
    })
    .ok()?;
    let bytes = zip.read(offset?).ok()?;
    Some(analyze(&String::from_utf8_lossy(&bytes)))
}

#[derive(Clone, Copy)]
enum State {
    Start,
    InHeader(usize),
    PastHeader,
    SkippingWhitespace,
    ReadingJar,
    Continuing,
    SkipLine,
}

fn analyze(text: &str) -> Manifest {
    let mut sections = 0;
    let mut files: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut state = State::Start;
    let flush = |files: &mut Vec<String>, current: &mut String| {
        if !current.is_empty() {
            files.push(std::mem::take(current));
        }
    };
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        let c = match c {
            '\r' => chars.next().unwrap_or(c),
            c => c,
        };
        state = match (state, c) {
            (State::Start, 'C') => State::InHeader(1),
            (State::Start, _) => State::SkipLine,
            (State::InHeader(_), '\n') => State::Start,
            (State::InHeader(at), c) if c != HEADER[at] => State::SkipLine,
            (State::InHeader(at), _) if at + 1 == HEADER.len() => State::PastHeader,
            (State::InHeader(at), _) => State::InHeader(at + 1),
            (State::PastHeader, ' ') => {
                sections += 1;
                State::SkippingWhitespace
            }
            (State::PastHeader, _) => {
                return Manifest {
                    valid: false,
                    sections,
                    files,
                };
            }
            (State::SkippingWhitespace | State::ReadingJar, '\n') => State::Continuing,
            (State::SkippingWhitespace | State::ReadingJar, ' ') => {
                flush(&mut files, &mut current);
                State::SkippingWhitespace
            }
            (State::SkippingWhitespace | State::ReadingJar, c) => {
                current.push(c);
                State::ReadingJar
            }
            (State::Continuing, ' ') => State::SkippingWhitespace,
            (State::Continuing, c) => {
                let named = !files.is_empty();
                flush(&mut files, &mut current);
                match c {
                    '\n' => State::Start,
                    'C' => State::InHeader(1),
                    _ if named => State::SkipLine,
                    _ => State::Start,
                }
            }
            (State::SkipLine, '\n') => State::Start,
            (State::SkipLine, _) => State::SkipLine,
        };
    }
    let valid = match state {
        State::Start | State::InHeader(_) => true,
        State::PastHeader | State::ReadingJar => false,
        State::SkippingWhitespace | State::Continuing => {
            flush(&mut files, &mut current);
            true
        }
        State::SkipLine => sections == 0 || !files.is_empty(),
    };
    Manifest {
        valid,
        sections,
        files,
    }
}

#[cfg(test)]
mod tests {
    use super::analyze;

    #[test]
    fn class_path_headers_are_read_like_manifest_analyzer() {
        for (text, valid, sections, files) in [
            ("Class-Path: a.jar\n", true, 1, &["a.jar"][..]),
            ("Class-Path: a.jar", false, 1, &[]),
            ("Class-Path:a.jar\n", false, 0, &[]),
            ("Class-Path: \n", true, 1, &[]),
            (
                "Class-Path: a.jar b.jar\r\n c.jar\r\n",
                true,
                1,
                &["a.jar", "b.jarc.jar"],
            ),
            ("Class-Path: a.jar \n b.jar\n", true, 1, &["a.jar", "b.jar"]),
            (
                "Class-Path: a.jar\n\nClass-Path: b.jar\n",
                true,
                2,
                &["a.jar", "b.jar"],
            ),
            (
                "Class-Path: a.jar\nDummy:\nClass-Path: b.jar\n",
                true,
                2,
                &["a.jar", "b.jar"],
            ),
            ("Name: x\nclass-path: a.jar\n", true, 0, &[]),
        ] {
            let found = analyze(text);
            assert_eq!(
                (found.valid, found.sections, found.files.as_slice()),
                (
                    valid,
                    sections,
                    files
                        .iter()
                        .map(|f| f.to_string())
                        .collect::<Vec<_>>()
                        .as_slice()
                ),
                "{text:?}"
            );
        }
    }
}
