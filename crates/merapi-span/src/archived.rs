use std::path::{Path, PathBuf};

const MARK: char = '\u{1}';

pub struct Archived<'a> {
    pub archive: &'a Path,
    pub offset: Option<u32>,
    pub entry: &'a str,
}

pub fn join(archive: &Path, offset: Option<u32>, entry: &str) -> PathBuf {
    let archive = archive.display();
    PathBuf::from(match offset {
        Some(offset) => format!("{archive}{MARK}{offset}{MARK}/{entry}"),
        None => format!("{archive}{MARK}/{entry}"),
    })
}

pub fn split(path: &Path) -> Option<Archived<'_>> {
    let (archive, rest) = path.to_str()?.split_once(MARK)?;
    let (offset, entry) = match rest.split_once(MARK) {
        Some((offset, entry)) => (Some(offset.parse().ok()?), entry),
        None => (None, rest),
    };
    Some(Archived {
        archive: Path::new(archive),
        offset,
        entry: entry.strip_prefix(['/', '\\'])?,
    })
}
