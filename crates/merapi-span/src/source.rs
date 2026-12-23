use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use parking_lot::RwLock;
use text_size::{TextRange, TextSize};

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct FileId(u32);

impl FileId {
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Span {
    pub file: FileId,
    pub range: TextRange,
}

impl Span {
    pub fn new(file: FileId, range: TextRange) -> Span {
        Span { file, range }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LineCol {
    pub line: u32,
    pub col_utf16: u32,
}

#[derive(Debug)]
pub struct SourceFile {
    id: FileId,
    path: PathBuf,
    text: Arc<str>,
    line_starts: OnceLock<Vec<TextSize>>,
    origins: Option<Origins>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Origin {
    pub start: TextSize,
    pub from: Option<TextSize>,
    pub len: TextSize,
    pub fixed: bool,
    pub unplaced: bool,
}

#[derive(Debug)]
struct Origins {
    file: Arc<SourceFile>,
    entries: Vec<Origin>,
}

impl SourceFile {
    fn new(id: FileId, path: PathBuf, text: Arc<str>) -> SourceFile {
        SourceFile {
            id,
            path,
            text,
            line_starts: OnceLock::new(),
            origins: None,
        }
    }

    #[inline]
    pub fn is_rewritten(&self) -> bool {
        self.origins.is_some()
    }

    pub fn origin(&self, offset: TextSize) -> Option<Origin> {
        let entries = &self.origins.as_ref()?.entries;
        let index = entries.partition_point(|e| e.start <= offset);
        let entry = *entries.get(index.checked_sub(1)?)?;
        let past = offset - entry.start;
        (past == TextSize::from(0) || past < entry.len).then(|| Origin {
            start: offset,
            from: entry
                .from
                .map(|from| if entry.fixed { from } else { from + past }),
            len: entry.len.checked_sub(past).unwrap_or_default(),
            fixed: entry.fixed,
            unplaced: entry.unplaced,
        })
    }

    pub fn original_line_index(&self, offset: TextSize) -> Option<usize> {
        let Some(origins) = &self.origins else {
            return Some(self.line_index(offset));
        };
        match self.origin(offset) {
            Some(origin) => origin.from.map(|from| origins.file.line_index(from)),
            None => Some(self.line_index(offset)),
        }
    }

    fn line_starts(&self) -> &[TextSize] {
        self.line_starts
            .get_or_init(|| compute_line_starts(&self.text))
    }

    pub fn id(&self) -> FileId {
        self.id
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn line_count(&self) -> usize {
        self.line_starts().len()
    }

    pub fn line_index(&self, offset: TextSize) -> usize {
        match self.line_starts().binary_search(&offset) {
            Ok(index) => index,
            Err(index) => index - 1,
        }
    }

    pub fn original_line_index_near(&self, offset: TextSize, hint: usize) -> Option<usize> {
        if self.origins.is_some() {
            return self.original_line_index(offset);
        }
        Some(self.line_index_near(offset, hint))
    }

    pub fn line_index_near(&self, offset: TextSize, hint: usize) -> usize {
        let starts = self.line_starts();
        for index in hint..hint + 3 {
            match starts.get(index) {
                Some(start) if *start <= offset => {}
                _ => break,
            }
            if starts.get(index + 1).is_none_or(|next| offset < *next) {
                return index;
            }
        }
        self.line_index(offset)
    }

    pub fn line_range(&self, line_index: usize) -> TextRange {
        let line_starts = self.line_starts();
        let start = line_starts[line_index];
        let end = line_starts
            .get(line_index + 1)
            .copied()
            .unwrap_or_else(|| TextSize::of(&*self.text));
        let line = &self.text[TextRange::new(start, end)];
        let content_len = line.trim_end_matches(['\n', '\r']).len();
        TextRange::at(start, TextSize::from(content_len as u32))
    }

    pub fn line_text(&self, line_index: usize) -> &str {
        &self.text[self.line_range(line_index)]
    }

    pub fn line_col(&self, offset: TextSize) -> LineCol {
        let line_index = self.line_index(offset);
        let start = self.line_starts()[line_index];
        let prefix = &self.text[TextRange::new(start, offset)];
        LineCol {
            line: line_index as u32 + 1,
            col_utf16: prefix.encode_utf16().count() as u32,
        }
    }
}

fn has_eol_candidate(word: u64) -> bool {
    let x = (word & 0xf8f8_f8f8_f8f8_f8f8) ^ 0x0808_0808_0808_0808;
    x.wrapping_sub(0x0101_0101_0101_0101) & !x & 0x8080_8080_8080_8080 != 0
}

fn compute_line_starts_with_cr(text: &str) -> Vec<TextSize> {
    let bytes = text.as_bytes();
    let mut starts = vec![TextSize::from(0)];
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\n' => starts.push(TextSize::from(i as u32 + 1)),
            b'\r' => {
                if bytes.get(i + 1) == Some(&b'\n') {
                    i += 1;
                }
                starts.push(TextSize::from(i as u32 + 1));
            }
            _ => {}
        }
        i += 1;
    }
    starts
}

fn compute_line_starts(text: &str) -> Vec<TextSize> {
    let bytes = text.as_bytes();
    let mut starts = Vec::with_capacity(bytes.len() / 64 + 1);
    starts.push(TextSize::from(0));
    let (chunks, remainder) = bytes.as_chunks::<8>();
    let mut i = 0usize;
    for chunk in chunks {
        let word = u64::from_ne_bytes(*chunk);
        if has_eol_candidate(word) {
            for (j, &b) in chunk.iter().enumerate() {
                if b == b'\n' {
                    starts.push(TextSize::from((i + j + 1) as u32));
                } else if b == b'\r' {
                    return compute_line_starts_with_cr(text);
                }
            }
        }
        i += 8;
    }
    for (j, &b) in remainder.iter().enumerate() {
        if b == b'\n' {
            starts.push(TextSize::from((i + j + 1) as u32));
        } else if b == b'\r' {
            return compute_line_starts_with_cr(text);
        }
    }
    starts
}

#[derive(Default)]
pub struct SourceMap {
    files: RwLock<Vec<Arc<SourceFile>>>,
}

impl SourceMap {
    pub fn new() -> SourceMap {
        SourceMap::default()
    }

    pub fn add(&self, path: impl Into<PathBuf>, text: impl Into<Arc<str>>) -> FileId {
        let mut files = self.files.write();
        let id = FileId(files.len() as u32);
        files.push(Arc::new(SourceFile::new(id, path.into(), text.into())));
        id
    }

    pub fn add_rewritten(
        &self,
        original: FileId,
        text: impl Into<Arc<str>>,
        entries: Vec<Origin>,
    ) -> FileId {
        let mut files = self.files.write();
        let id = FileId(files.len() as u32);
        let original = files[original.index()].clone();
        let mut file = SourceFile::new(id, original.path.clone(), text.into());
        file.origins = Some(Origins {
            file: original,
            entries,
        });
        files.push(Arc::new(file));
        id
    }

    pub fn get(&self, id: FileId) -> Arc<SourceFile> {
        self.files.read()[id.index()].clone()
    }

    pub fn len(&self) -> usize {
        self.files.read().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_index_near_matches_line_index() {
        let file = SourceFile::new(FileId(0), "A.java".into(), "a\n\nbc\nd\ne\nf".into());
        for hint in 0..8 {
            for offset in 0..=file.text().len() as u32 {
                let offset = TextSize::from(offset);
                assert_eq!(file.line_index_near(offset, hint), file.line_index(offset));
            }
        }
    }

    #[test]
    fn java_line_terminators() {
        let map = SourceMap::new();
        let id = map.add("A.java", "a\nb\r\nc\rd");
        let file = map.get(id);
        assert_eq!(file.line_count(), 4);
        assert_eq!(file.line_text(0), "a");
        assert_eq!(file.line_text(1), "b");
        assert_eq!(file.line_text(2), "c");
        assert_eq!(file.line_text(3), "d");
        assert_eq!(
            file.line_col(TextSize::from(5)),
            LineCol {
                line: 3,
                col_utf16: 0
            }
        );
    }

    #[test]
    fn utf16_columns() {
        let map = SourceMap::new();
        let id = map.add("A.java", "String s = \"\u{1F600}\"; int x;");
        let file = map.get(id);
        let offset = file.text().find("int").unwrap();
        assert_eq!(file.line_col(TextSize::from(offset as u32)).col_utf16, 17);
    }
}
