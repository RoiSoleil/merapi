#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Problem {
    InvalidTag,
    UnexpectedTag,
    UnterminatedInlineTag,
    MissingTagDescription,
    EmptyTag(&'static str),
    DuplicateReturn,
    MissingParamName,
    InvalidParamName,
    InvalidParamTypeParameter,
    MissingThrowsName,
    InvalidThrowsClass,
    MissingUsesName,
    InvalidUsesClass,
    MissingProvidesName,
    InvalidProvidesClass,
    MissingReference,
    InvalidReference,
    InvalidUrlReference,
    InvalidHref,
    InvalidArguments,
    MalformedReference,
    MissingHash,
    UnexpectedText,
    InvalidValueReference,
    InvalidMemberQualification,
    InvalidSnippet,
}

impl Problem {
    pub fn follows_visibility(self) -> bool {
        matches!(
            self,
            Problem::MissingTagDescription
                | Problem::EmptyTag(_)
                | Problem::MissingParamName
                | Problem::MissingThrowsName
                | Problem::MissingUsesName
                | Problem::MissingProvidesName
                | Problem::MissingReference
                | Problem::InvalidValueReference
        )
    }
}

pub type Range = (usize, usize);

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Name {
    pub text: String,
    pub range: Range,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TypeName {
    pub module: Vec<Name>,
    pub names: Vec<Name>,
    pub tag: Range,
}

impl TypeName {
    pub fn range(&self) -> Range {
        let names = || self.module.iter().chain(&self.names);
        let start = names().next().map_or(0, |n| n.range.0);
        (start, names().next_back().map_or(start, |n| n.range.1))
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Argument {
    pub ty: TypeName,
    pub dims: usize,
    pub varargs: bool,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Target {
    Type,
    Field(Name),
    Method(Name, Vec<Argument>),
    Constructor(Vec<Name>, Vec<Argument>),
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Reference {
    pub receiver: Option<TypeName>,
    pub target: Target,
    pub range: Range,
    pub member: usize,
    pub value: bool,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Param {
    pub name: Name,
    pub tag: Range,
}

#[derive(Default, Debug)]
pub struct Doc {
    pub problems: Vec<(Problem, Range)>,
    pub params: Vec<Param>,
    pub late_params: Vec<Param>,
    pub type_params: Vec<Param>,
    pub throws: Vec<TypeName>,
    pub references: Vec<Reference>,
    pub uses: Vec<TypeName>,
    pub provides: Vec<TypeName>,
    pub returns: Option<(Range, bool)>,
    pub inherited: Vec<Range>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tag {
    None,
    Deprecated,
    Param,
    Return,
    Throws,
    Exception,
    See,
    Link,
    Linkplain,
    InheritDoc,
    Value,
    Category,
    Author,
    Serial,
    SerialData,
    SerialField,
    Since,
    Version,
    Code,
    Literal,
    DocRoot,
    SystemProperty,
    Uses,
    Provides,
    Hidden,
    Index,
    Summary,
    ApiNote,
    ImplSpec,
    ImplNote,
    Snippet,
    Other,
}

impl Tag {
    fn named(name: &str) -> Tag {
        match name {
            "deprecated" => Tag::Deprecated,
            "param" => Tag::Param,
            "return" => Tag::Return,
            "throws" => Tag::Throws,
            "exception" => Tag::Exception,
            "see" => Tag::See,
            "link" => Tag::Link,
            "linkplain" => Tag::Linkplain,
            "inheritDoc" => Tag::InheritDoc,
            "value" => Tag::Value,
            "category" => Tag::Category,
            "author" => Tag::Author,
            "serial" => Tag::Serial,
            "serialData" => Tag::SerialData,
            "serialField" => Tag::SerialField,
            "since" => Tag::Since,
            "version" => Tag::Version,
            "code" => Tag::Code,
            "literal" => Tag::Literal,
            "docRoot" => Tag::DocRoot,
            "systemProperty" => Tag::SystemProperty,
            "uses" => Tag::Uses,
            "provides" => Tag::Provides,
            "hidden" => Tag::Hidden,
            "index" => Tag::Index,
            "summary" => Tag::Summary,
            "apiNote" => Tag::ApiNote,
            "implSpec" => Tag::ImplSpec,
            "implNote" => Tag::ImplNote,
            "snippet" => Tag::Snippet,
            _ => Tag::Other,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Tag::Deprecated => "deprecated",
            Tag::Author => "author",
            Tag::Serial => "serial",
            Tag::SerialData => "serialData",
            Tag::SerialField => "serialField",
            Tag::Since => "since",
            Tag::Version => "version",
            Tag::Code => "code",
            Tag::Literal => "literal",
            Tag::SystemProperty => "systemProperty",
            Tag::Index => "index",
            Tag::Summary => "summary",
            Tag::ApiNote => "apiNote",
            Tag::ImplSpec => "implSpec",
            Tag::ImplNote => "implNote",
            Tag::Snippet => "snippet",
            _ => "",
        }
    }

    fn described(self) -> bool {
        !self.name().is_empty() && self != Tag::Snippet
    }

    fn inline(self) -> bool {
        matches!(
            self,
            Tag::Link
                | Tag::Linkplain
                | Tag::InheritDoc
                | Tag::Value
                | Tag::Code
                | Tag::Literal
                | Tag::DocRoot
                | Tag::SystemProperty
                | Tag::Index
                | Tag::Summary
                | Tag::Snippet
        )
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tok {
    Identifier,
    Keyword,
    Dot,
    Ellipsis,
    Comma,
    LParen,
    RParen,
    LBracket,
    RBracket,
    RBrace,
    Less,
    LeftShift,
    Greater,
    Multiply,
    Divide,
    Equal,
    String,
    Space,
    Error,
    Other,
    Eof,
}

struct Invalid;

type Parsed<T> = Result<T, Invalid>;

fn is_space(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\n' | b'\r' | 0x0c)
}

fn is_start(c: u8) -> bool {
    c.is_ascii_alphabetic() || matches!(c, b'_' | b'$') || c >= 0x80
}

fn is_part(c: u8) -> bool {
    is_start(c) || c.is_ascii_digit()
}

fn keyword(word: &[u8]) -> Option<Tok> {
    const NAMED: &[&str] = &[
        "abstract",
        "assert",
        "boolean",
        "break",
        "byte",
        "case",
        "catch",
        "char",
        "class",
        "continue",
        "default",
        "do",
        "double",
        "else",
        "extends",
        "false",
        "final",
        "finally",
        "float",
        "for",
        "if",
        "implements",
        "import",
        "instanceof",
        "int",
        "interface",
        "long",
        "native",
        "new",
        "null",
        "package",
        "private",
        "protected",
        "public",
        "short",
        "static",
        "strictfp",
        "super",
        "switch",
        "synchronized",
        "this",
        "throw",
        "transient",
        "true",
        "try",
        "void",
        "volatile",
        "while",
    ];
    const OTHERS: &[&str] = &["enum", "goto", "const", "return", "throws"];
    let word = std::str::from_utf8(word).ok()?;
    if NAMED.contains(&word) {
        return Some(Tok::Keyword);
    }
    OTHERS.contains(&word).then_some(Tok::Other)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Group {
    None,
    Param,
    Throws,
    See,
}

struct Parser<'a> {
    source: Vec<u8>,
    end: usize,
    newlines: Vec<usize>,
    line: usize,
    line_end: usize,
    index: usize,
    position: usize,
    token_start: usize,
    current: u8,
    spaces: bool,
    skip_comments: bool,
    token: Option<Tok>,
    previous: usize,
    star: Option<usize>,
    line_started: bool,
    inline_started: bool,
    inline_start: usize,
    inline_return: bool,
    inline_return_start: usize,
    inline_return_braces: usize,
    tag: Tag,
    tag_start: usize,
    tag_end: usize,
    waiting: Tag,
    last_block: Tag,
    text_start: Option<usize>,
    names: Vec<Name>,
    lengths: Vec<usize>,
    last_name_end: usize,
    member: usize,
    group: Group,
    thrown: bool,
    inline_returns: bool,
    implicit: &'a str,
    doc: Doc,
}

pub fn parse(text: &str, implicit: &str, source_level: u8) -> Doc {
    let translated = text
        .contains("\\u")
        .then(|| merapi_syntax::unicode::translate(text));
    let decoded = translated.as_ref().map_or(text, |t| t.text());
    let mut source = decoded.as_bytes().to_vec();
    let Some(first) = source.iter().position(|c| *c == b'@') else {
        return Doc::default();
    };
    let end = source.len() - 1;
    let newlines: Vec<usize> = (0..=end).filter(|i| source[*i] == b'\n').collect();
    source.extend_from_slice(b"\n\n");
    let mut parser = Parser {
        source,
        end,
        line: newlines.partition_point(|n| *n < first),
        newlines,
        line_end: 0,
        index: 0,
        position: 0,
        token_start: 0,
        current: 0,
        spaces: false,
        skip_comments: false,
        token: None,
        previous: 0,
        star: None,
        line_started: false,
        inline_started: false,
        inline_start: 0,
        inline_return: false,
        inline_return_start: 0,
        inline_return_braces: 0,
        tag: Tag::None,
        tag_start: 0,
        tag_end: 0,
        waiting: Tag::None,
        last_block: Tag::None,
        text_start: None,
        names: Vec::new(),
        lengths: Vec::new(),
        last_name_end: 0,
        member: 0,
        group: Group::None,
        thrown: false,
        inline_returns: source_level >= 16,
        implicit,
        doc: Doc::default(),
    };
    parser.comment();
    let mut doc = parser.doc;
    if let Some(translated) = &translated {
        let map = |i: usize| translated.raw_offset(i as u32) as usize;
        remap_doc(&mut doc, &map);
    }
    doc
}

fn remap_range<F: Fn(usize) -> usize>(range: Range, map: &F) -> Range {
    let start = map(range.0);
    let end = match range.1 >= range.0 {
        true => map(range.1 + 1).saturating_sub(1).max(start),
        false => start,
    };
    (start, end)
}

fn remap_name<F: Fn(usize) -> usize>(name: &mut Name, map: &F) {
    name.range = remap_range(name.range, map);
}

fn remap_type_name<F: Fn(usize) -> usize>(name: &mut TypeName, map: &F) {
    for part in &mut name.module {
        remap_name(part, map);
    }
    for part in &mut name.names {
        remap_name(part, map);
    }
    name.tag = remap_range(name.tag, map);
}

fn remap_arguments<F: Fn(usize) -> usize>(arguments: &mut [Argument], map: &F) {
    for argument in arguments {
        remap_type_name(&mut argument.ty, map);
    }
}

fn remap_doc<F: Fn(usize) -> usize>(doc: &mut Doc, map: &F) {
    for (_, range) in &mut doc.problems {
        *range = remap_range(*range, map);
    }
    for param in &mut doc.params {
        remap_name(&mut param.name, map);
        param.tag = remap_range(param.tag, map);
    }
    for param in &mut doc.late_params {
        remap_name(&mut param.name, map);
        param.tag = remap_range(param.tag, map);
    }
    for param in &mut doc.type_params {
        remap_name(&mut param.name, map);
        param.tag = remap_range(param.tag, map);
    }
    for name in &mut doc.throws {
        remap_type_name(name, map);
    }
    for reference in &mut doc.references {
        if let Some(receiver) = &mut reference.receiver {
            remap_type_name(receiver, map);
        }
        match &mut reference.target {
            Target::Type => {}
            Target::Field(name) => remap_name(name, map),
            Target::Method(name, arguments) => {
                remap_name(name, map);
                remap_arguments(arguments, map);
            }
            Target::Constructor(names, arguments) => {
                for name in names {
                    remap_name(name, map);
                }
                remap_arguments(arguments, map);
            }
        }
        reference.range = remap_range(reference.range, map);
        reference.member = map(reference.member);
    }
    for name in &mut doc.uses {
        remap_type_name(name, map);
    }
    for name in &mut doc.provides {
        remap_type_name(name, map);
    }
    if let Some((range, _)) = &mut doc.returns {
        *range = remap_range(*range, map);
    }
    for range in &mut doc.inherited {
        *range = remap_range(*range, map);
    }
}

impl Parser<'_> {
    fn report(&mut self, problem: Problem, start: usize, end: usize) {
        self.doc.problems.push((problem, (start, end)));
    }

    fn read(&mut self) -> u8 {
        let c = self.source[self.index];
        self.index += 1;
        c
    }

    fn peek(&self) -> u8 {
        self.source[self.index]
    }

    fn update_line_end(&mut self) {
        while self.index > self.line_end + 1 {
            if self.line < self.newlines.len() {
                self.line += 1;
                self.line_end = match self.newlines.get(self.line) {
                    Some(end) => end - 1,
                    None => self.end,
                };
            } else {
                self.line_end = self.end;
                return;
            }
        }
    }

    fn consume(&mut self) {
        self.token = None;
        self.update_line_end();
    }

    fn scan(&mut self) -> Parsed<Tok> {
        let eof = self.end + 1;
        loop {
            let white = self.position;
            loop {
                self.token_start = self.position;
                if self.position >= eof {
                    self.position = eof + 1;
                    return Ok(Tok::Eof);
                }
                self.current = self.source[self.position];
                self.position += 1;
                if !is_space(self.current) {
                    break;
                }
            }
            if self.spaces && white != self.position - 1 {
                self.position -= 1;
                self.token_start = white;
                return Ok(Tok::Space);
            }
            let next = self.source[self.position];
            let one = |p: &mut Self| p.position += 1;
            return Ok(match self.current {
                b'/' if next == b'/' && !self.skip_comments => {
                    while self.position < eof && self.source[self.position] != b'\n' {
                        self.position += 1;
                    }
                    continue;
                }
                b'/' if next == b'*' && !self.skip_comments => {
                    let rest = &self.source[self.position + 1..eof];
                    let Some(close) = rest.windows(2).position(|w| w == b"*/") else {
                        self.position = eof;
                        return Err(Invalid);
                    };
                    self.position += close + 3;
                    continue;
                }
                b'/' => Tok::Divide,
                b'(' => Tok::LParen,
                b')' => Tok::RParen,
                b'[' => Tok::LBracket,
                b']' => Tok::RBracket,
                b'}' => Tok::RBrace,
                b',' => Tok::Comma,
                b'.' if next == b'.' && self.source[self.position + 1] == b'.' => {
                    self.position += 2;
                    Tok::Ellipsis
                }
                b'.' if next.is_ascii_digit() => self.number(),
                b'.' => Tok::Dot,
                b'<' if next == b'<' => {
                    one(self);
                    Tok::LeftShift
                }
                b'<' if next == b'=' => {
                    one(self);
                    Tok::Other
                }
                b'<' => Tok::Less,
                b'>' if matches!(next, b'>' | b'=') => {
                    one(self);
                    Tok::Other
                }
                b'>' => Tok::Greater,
                b'*' if next == b'=' => {
                    one(self);
                    Tok::Other
                }
                b'*' => Tok::Multiply,
                b'=' if next == b'=' => {
                    one(self);
                    Tok::Other
                }
                b'=' => Tok::Equal,
                b'"' => return self.string(),
                b'\'' => return self.character(),
                c if is_start(c) => {
                    while is_part(self.source[self.position]) {
                        self.position += 1;
                    }
                    self.current = self.source[self.position];
                    keyword(&self.source[self.token_start..self.position])
                        .unwrap_or(Tok::Identifier)
                }
                c if c.is_ascii_digit() => self.number(),
                b'{' | b';' | b':' | b'?' | b'~' | b'!' | b'+' | b'-' | b'&' | b'|' | b'^'
                | b'%' | b'@' => Tok::Other,
                _ => Tok::Error,
            });
        }
    }

    fn number(&mut self) -> Tok {
        while is_part(self.source[self.position]) || self.source[self.position] == b'.' {
            self.position += 1;
        }
        Tok::Other
    }

    fn string(&mut self) -> Parsed<Tok> {
        loop {
            if self.position > self.end {
                return Err(Invalid);
            }
            self.current = self.source[self.position];
            self.position += 1;
            match self.current {
                b'"' => return Ok(Tok::String),
                b'\\' => self.position += 1,
                b'\n' | b'\r' => {
                    let rest = &self.source[self.position..self.end];
                    let near = rest.iter().take(50).take_while(|c| **c != b'\n');
                    if let Some(close) = near.copied().position(|c| c == b'"') {
                        self.position += close + 1;
                    }
                    return Err(Invalid);
                }
                _ => {}
            }
        }
    }

    fn character(&mut self) -> Parsed<Tok> {
        self.current = self.source[self.position];
        self.position += 1;
        if matches!(self.current, b'\n' | b'\r' | b'\'') {
            return Err(Invalid);
        }
        if self.current == b'\\' {
            self.position += 1;
        }
        if self.source[self.position] == b'\'' {
            self.position += 1;
            return Ok(Tok::Other);
        }
        let rest = &self.source[self.position..self.end];
        let near = rest.iter().take(20).take_while(|c| **c != b'\n');
        if let Some(close) = near.copied().position(|c| c == b'\'') {
            self.position += close + 1;
        }
        Err(Invalid)
    }

    fn next(&mut self) -> Parsed<Tok> {
        if let Some(token) = self.token {
            return Ok(token);
        }
        self.previous = self.position;
        let mut token = self.scan()?;
        if self.position > self.line_end + 1 {
            while token == Tok::Multiply {
                token = self.scan()?;
            }
        }
        self.token = Some(token);
        self.index = self.position;
        self.line_started = true;
        Ok(token)
    }

    fn next_safely(&mut self) -> Tok {
        self.next().unwrap_or(Tok::Error)
    }

    fn rescan(&mut self) {
        self.index = self.previous;
        self.position = self.previous;
        self.token = None;
    }

    fn token_end(&self) -> usize {
        self.position.saturating_sub(1).min(self.line_end)
    }

    fn malformed_end(&self) -> usize {
        let end = self.star.unwrap_or(self.line_end);
        match self.source[end] {
            b'\n' => end - 1,
            _ => end,
        }
    }

    fn push_name(&mut self, starts: bool) {
        let range = (self.token_start, self.position - 1);
        let text = String::from_utf8_lossy(&self.source[range.0..=range.1]).into_owned();
        self.names.push(Name { text, range });
        match self.lengths.last_mut().filter(|_| !starts) {
            Some(length) => *length += 1,
            None => self.lengths.push(1),
        }
    }

    fn text(&mut self) {
        self.waiting = Tag::None;
    }

    fn missing_description(&mut self) {
        let waiting = std::mem::replace(&mut self.waiting, Tag::None);
        if waiting == Tag::None || self.inline_started {
            return;
        }
        if matches!(waiting, Tag::Param | Tag::Throws) {
            if let (Some(first), Some(last)) = (self.names.first(), self.names.last()) {
                let (start, end) = (first.range.0, last.range.1);
                self.report(Problem::MissingTagDescription, start, end);
            }
        } else {
            self.report(
                Problem::EmptyTag(waiting.name()),
                self.tag_start,
                self.tag_end,
            );
        }
    }

    fn refresh_inline(&mut self) {
        let waiting = std::mem::replace(&mut self.waiting, Tag::None);
        if waiting != Tag::None {
            self.report(
                Problem::EmptyTag(waiting.name()),
                self.tag_start,
                self.tag_end,
            );
        }
    }

    fn refresh_return(&mut self) {
        if self.tag == Tag::Return
            && let Some((_, empty)) = &mut self.doc.returns
        {
            *empty = false;
        }
    }

    fn comment(&mut self) {
        let start = match self.line {
            0 => 0,
            line => self.newlines[line - 1] + 1,
        };
        self.position = start;
        self.index = start;
        let mut next = 0;
        if start == 0 {
            self.index = 2;
            next = self.read();
            while self.peek() == b'*' {
                next = self.read();
            }
        }
        self.line_end = match self.newlines.get(self.line) {
            Some(end) => end.saturating_sub(1),
            None => self.end,
        };
        let mut plain = false;
        let mut braces = 0usize;
        let mut text_end = 0;
        let mut tag_line_end = 0;
        let mut inline_line_end = 0;
        while self.index < self.end {
            let mut previous = self.index;
            let before = next;
            if self.index > self.line_end + 1 {
                self.update_line_end();
            }
            next = match self.token {
                None => self.read(),
                Some(token) => {
                    previous = self.token_start;
                    let c = match token {
                        Tok::RBrace => b'}',
                        Tok::Multiply => b'*',
                        _ => self.current,
                    };
                    self.consume();
                    c
                }
            };
            let pending = |p: &Self, end: usize| p.text_start.is_some_and(|start| start < end);
            match next {
                b'@' => {
                    if plain {
                        if !self.line_started {
                            if braces > 0 {
                                self.report(
                                    Problem::UnterminatedInlineTag,
                                    self.inline_start,
                                    inline_line_end,
                                );
                            }
                            plain = false;
                            self.inline_started = false;
                            braces = 0;
                        }
                    } else if !self.line_started || before == b'{' {
                        if self.inline_started && !self.inline_return {
                            self.inline_started = false;
                            let end = previous.min(inline_line_end);
                            self.report(Problem::UnterminatedInlineTag, self.inline_start, end);
                            if pending(self, text_end) {
                                self.text();
                            }
                        }
                        if before == b'{' {
                            if pending(self, text_end) {
                                self.text();
                            }
                            self.inline_started = true;
                            inline_line_end = self.line_end;
                        } else if pending(self, tag_line_end) {
                            self.text();
                        }
                        self.position = self.index;
                        self.token = None;
                        if self.parse_tag(previous) {
                            if matches!(self.tag, Tag::Literal | Tag::Code) {
                                plain = true;
                                braces += 1;
                            }
                        } else {
                            self.text_start = Some(self.tag_end + 1);
                            tag_line_end = self.line_end;
                            text_end = self.index;
                            if matches!(self.tag, Tag::Literal | Tag::Code) {
                                plain = true;
                                braces += 1;
                            }
                        }
                    } else {
                        text_end = self.index;
                        self.refresh_return();
                    }
                    self.line_started = true;
                }
                b'\r' | b'\n' => {
                    if self.line_started && pending(self, text_end) {
                        self.text();
                    }
                    self.line_started = false;
                    self.text_start = None;
                }
                b'}' => {
                    self.refresh_return();
                    if plain {
                        inline_line_end = self.line_end;
                        braces = braces.saturating_sub(1);
                        plain = braces != 0;
                    }
                    let literal = matches!(self.tag, Tag::Literal | Tag::Code);
                    let closes = self.inline_started && !plain && !(literal && braces != 0);
                    if self.inline_started {
                        text_end = self.index - 1;
                        let as_text = plain || self.inline_return && self.inline_return_braces > 0;
                        if !as_text {
                            if self.line_started && pending(self, text_end) {
                                self.text();
                            }
                            self.refresh_inline();
                            if !self.inline_return || self.inline_return_braces == 0 {
                                self.text_start = Some(self.index);
                            }
                        } else if matches!(self.source[self.index], b'\n' | b'\r')
                            && !self.tag_on_line(previous)
                        {
                            self.text();
                        }
                        if closes {
                            self.inline_started = false;
                        }
                        if self.inline_return {
                            if self.inline_return_braces > 0 {
                                self.inline_return_braces -= 1;
                                self.inline_started = true;
                            } else if self.inline_start > self.inline_return_start {
                                self.inline_started = true;
                                self.inline_start = self.inline_return_start;
                            } else {
                                self.inline_return = false;
                            }
                        }
                    } else if !self.line_started {
                        self.text_start = Some(previous);
                    }
                    self.line_started = true;
                    text_end = self.index;
                }
                b'{' => {
                    self.refresh_return();
                    let mut keeps = plain;
                    if plain {
                        braces += 1;
                        if matches!(self.source[self.index], b'\n' | b'\r') {
                            self.text();
                        }
                    } else if self.inline_started {
                        if self.tag == Tag::Return {
                            self.inline_return = true;
                            self.inline_return_start = self.inline_start;
                        }
                        if self.inline_return && self.peek() != b'@' {
                            self.inline_return_braces += 1;
                            keeps = true;
                        } else {
                            if self.line_started && pending(self, text_end) {
                                self.text();
                            }
                            self.inline_started = false;
                            if !self.inline_return {
                                let end = previous.min(inline_line_end);
                                self.report(Problem::UnterminatedInlineTag, self.inline_start, end);
                            }
                            self.refresh_inline();
                            text_end = self.index;
                        }
                    } else if self.peek() != b'@' {
                        self.text_start.get_or_insert(previous);
                        text_end = self.index;
                    }
                    if !self.line_started && !self.inline_return {
                        self.text_start = Some(previous);
                    }
                    self.line_started = true;
                    if !keeps {
                        self.inline_start = previous;
                    }
                }
                0x0c | b' ' | b'\t' => {}
                b'*' => {
                    if before != b'*' {
                        self.star = Some(previous);
                    }
                }
                b'/' if before == b'*' => {}
                _ => {
                    self.refresh_return();
                    if !self.line_started || self.text_start.is_none() {
                        self.text_start = Some(previous);
                    }
                    self.line_started = true;
                    text_end = self.index;
                }
            }
        }
        let limit = self.star.map_or(0, |s| s.saturating_sub(1));
        if self.inline_started || plain {
            let end = match self.index >= self.end {
                true => inline_line_end,
                false => limit.min(inline_line_end),
            };
            self.report(Problem::UnterminatedInlineTag, self.inline_start, end);
            if self.line_started && self.text_start.is_some_and(|s| s < text_end) {
                self.text();
            }
            self.refresh_inline();
            self.inline_started = false;
        } else if self.line_started && self.text_start.is_some_and(|s| s <= text_end) {
            self.text();
        }
        self.missing_description();
    }

    fn tag_on_line(&self, position: usize) -> bool {
        let line = self.source[..position]
            .iter()
            .rposition(|c| matches!(c, b'\n' | b'\r'))
            .map_or(0, |i| i + 1);
        self.source[line..position].windows(2).any(|w| w == b"{@")
    }

    fn parse_tag(&mut self, previous: usize) -> bool {
        self.missing_description();
        self.tag_start = self.index;
        self.tag_end = previous;
        self.token_start = self.index;
        let empty = self.index;
        let first = self.read();
        if matches!(first, b'*' | b'}' | b'#') || is_space(first) {
            self.report(Problem::InvalidTag, previous, empty);
            self.text_start.get_or_insert(empty);
            self.current = first;
            self.tag = Tag::None;
            return false;
        }
        let mut valid = true;
        let mut position;
        loop {
            position = self.index;
            let c = self.read();
            self.current = c;
            match c {
                b'*' | b'}' => break,
                b'#' => valid = false,
                c if is_space(c) => break,
                _ => {}
            }
        }
        self.tag_end = position - 1;
        self.position = position;
        self.index = position;
        if !valid {
            self.report(Problem::InvalidTag, self.tag_start, self.tag_end);
            self.text_start.get_or_insert(self.index);
            return false;
        }
        let name = String::from_utf8_lossy(&self.source[self.tag_start..position]).into_owned();
        let inline = self.inline_started;
        self.tag = match Tag::named(&name) {
            Tag::Code | Tag::Literal if !inline => Tag::Other,
            tag => tag,
        };
        if self.tag == Tag::Other && name.starts_with("snippet") {
            self.report(Problem::InvalidSnippet, self.tag_start, self.tag_end);
        }
        match self.tag {
            Tag::Category if !inline => {
                if self.next_safely() == Tok::Identifier {
                    self.names.clear();
                    self.lengths.clear();
                    self.push_name(true);
                }
            }
            Tag::Throws | Tag::Exception if !inline => {
                let parsed = self.throws();
                self.waiting = match parsed {
                    true => Tag::Throws,
                    false => Tag::None,
                };
            }
            Tag::InheritDoc => {
                let range = (self.tag_start, self.tag_end);
                match self.last_block {
                    Tag::Return | Tag::Throws | Tag::Exception | Tag::Param | Tag::None => {
                        self.doc.inherited.push(range)
                    }
                    _ => self.report(Problem::UnexpectedTag, range.0, range.1),
                }
            }
            Tag::Link | Tag::Linkplain if inline => {
                self.reference(true);
            }
            Tag::See if !inline => {
                self.reference(true);
            }
            Tag::Value if inline => {
                self.reference(false);
            }
            Tag::Param if !inline => {
                let parsed = self.param();
                self.waiting = match parsed {
                    true => Tag::Param,
                    false => Tag::None,
                };
            }
            Tag::Provides | Tag::Uses if !inline => self.service(),
            Tag::Return if self.inline_returns || !inline => {
                let range = (self.token_start, self.position - 1);
                match self.doc.returns {
                    None => self.doc.returns = Some((range, true)),
                    Some(_) => self.report(Problem::DuplicateReturn, range.0, range.1),
                }
            }
            Tag::Snippet if inline => self.snippet(),
            tag if tag.described() => self.waiting = tag,
            _ => {}
        }
        self.text_start = Some(self.index);
        if self.tag == Tag::Other {
            return false;
        }
        if !inline {
            self.last_block = self.tag;
        }
        let both = self.tag == Tag::Return && self.inline_returns;
        let accepted = both || self.tag.inline() == inline;
        if !accepted {
            self.report(Problem::UnexpectedTag, self.tag_start, self.tag_end);
            self.tag = Tag::Other;
            self.waiting = Tag::None;
        }
        accepted
    }

    fn snippet(&mut self) {
        let mut depth = 1usize;
        while self.index < self.end {
            match self.source[self.index] {
                b'{' => depth += 1,
                b'}' => depth -= 1,
                _ => {}
            }
            if depth == 0 {
                break;
            }
            self.index += 1;
        }
        self.position = self.index;
        self.update_line_end();
    }

    fn throws(&mut self) -> bool {
        let start = self.position;
        match self.qualified_name(true, false) {
            Ok(Some(name)) => {
                self.group = Group::Throws;
                self.thrown = true;
                self.doc.throws.push(name);
                return true;
            }
            Ok(None) => self.report(Problem::MissingThrowsName, self.tag_start, self.tag_end),
            Err(Invalid) => {
                self.report(Problem::InvalidThrowsClass, start, self.token_end());
            }
        }
        self.position = start;
        self.index = start;
        self.token = None;
        false
    }

    fn service(&mut self) {
        let start = self.position;
        let uses = self.tag == Tag::Uses;
        match self.qualified_name(true, false) {
            Ok(Some(name)) if uses => self.doc.uses.push(name),
            Ok(Some(name)) => self.doc.provides.push(name),
            Ok(None) => {
                let problem = match uses {
                    true => Problem::MissingUsesName,
                    false => Problem::MissingProvidesName,
                };
                self.report(problem, self.tag_start, self.tag_end);
            }
            Err(Invalid) => {
                let problem = match uses {
                    true => Problem::InvalidUsesClass,
                    false => Problem::InvalidProvidesClass,
                };
                self.report(problem, start, self.token_end());
            }
        }
    }

    fn param(&mut self) -> bool {
        let spaces = std::mem::replace(&mut self.spaces, true);
        let parsed = self.param_name();
        self.spaces = spaces;
        parsed
    }

    fn restart(&mut self, start: usize) -> bool {
        self.position = start;
        self.index = start;
        self.token = None;
        false
    }

    fn param_name(&mut self) -> bool {
        let mut start = self.tag_start;
        let mut end = self.tag_end;
        if !is_space(self.current) {
            self.report(Problem::InvalidTag, start, self.position - 1);
            return self.restart(start);
        }
        self.names.clear();
        self.lengths.clear();
        let mut lines = self.position > self.line_end + 1;
        let mut generic = false;
        let mut valid = true;
        let mut empty = true;
        let token_end = |p: &Self, lines: bool| match lines {
            true => p.line_end,
            false => p.position - 1,
        };
        let mut token = Tok::Error;
        loop {
            self.token = None;
            match self.next() {
                Ok(t) => token = t,
                Err(Invalid) => valid = false,
            }
            match token {
                Tok::Identifier | Tok::Less if valid => {
                    self.push_name(true);
                    start = self.token_start;
                    end = token_end(self, lines);
                    generic = token == Tok::Less;
                    break;
                }
                Tok::Space => {
                    if self.position > self.line_end + 1 {
                        lines = true;
                    }
                    if valid {
                        continue;
                    }
                }
                Tok::Eof => {}
                _ => {
                    if token == Tok::LeftShift {
                        generic = true;
                    }
                    if valid && !lines {
                        start = self.token_start;
                    }
                    valid = false;
                    if !lines {
                        empty = false;
                        end = token_end(self, lines);
                        continue;
                    }
                    end = self.line_end;
                }
            }
            let problem = match (empty, generic) {
                (true, _) => Problem::MissingParamName,
                (_, true) => Problem::InvalidParamTypeParameter,
                _ => Problem::InvalidParamName,
            };
            self.report(problem, start, end);
            return self.restart(start);
        }
        if generic {
            loop {
                self.token = None;
                match self.next() {
                    Ok(t) => token = t,
                    Err(Invalid) => valid = false,
                }
                match token {
                    Tok::Space if valid && self.position <= self.line_end + 1 => {}
                    Tok::Space | Tok::Eof => {
                        self.report(Problem::InvalidParamTypeParameter, start, end);
                        return self.restart(start);
                    }
                    Tok::Identifier => {
                        end = token_end(self, lines);
                        if valid {
                            self.push_name(false);
                            break;
                        }
                    }
                    _ => {
                        end = token_end(self, lines);
                        valid = false;
                    }
                }
            }
            let mut spaced = false;
            loop {
                self.token = None;
                match self.next() {
                    Ok(t) => token = t,
                    Err(Invalid) => valid = false,
                }
                if token == Tok::Space {
                    if self.position > self.line_end + 1 {
                        lines = true;
                        valid = false;
                    }
                    spaced = true;
                    if valid {
                        continue;
                    }
                }
                match token {
                    Tok::Space | Tok::Eof => {
                        self.report(Problem::InvalidParamTypeParameter, start, end);
                        return self.restart(start);
                    }
                    Tok::Greater => {
                        end = token_end(self, lines);
                        if valid {
                            self.push_name(false);
                            break;
                        }
                    }
                    _ => {
                        if !spaced {
                            end = token_end(self, lines);
                        }
                        valid = false;
                    }
                }
            }
        }
        self.token = None;
        let restart = self.position;
        if let Ok(t) = self.next() {
            token = t;
            self.consume();
        }
        if token == Tok::Space {
            self.position = restart;
            self.index = restart;
            self.token = None;
            return self.push_param(generic);
        }
        self.token = None;
        end = token_end(self, lines);
        loop {
            match self.next() {
                Ok(Tok::Space | Tok::Eof) => break,
                Ok(_) => {
                    self.token = None;
                    end = token_end(self, lines);
                }
                Err(Invalid) => {
                    end = self.line_end;
                    break;
                }
            }
        }
        let problem = match generic {
            true => Problem::InvalidParamTypeParameter,
            false => Problem::InvalidParamName,
        };
        self.report(problem, start, end);
        self.restart(start)
    }

    fn push_param(&mut self, generic: bool) -> bool {
        let Some(name) = self.names.get(usize::from(generic)).cloned() else {
            return false;
        };
        let param = Param {
            name,
            tag: (self.tag_start, self.tag_end),
        };
        if generic {
            if self.group == Group::Throws {
                return false;
            }
            self.doc.type_params.push(param);
        } else {
            if self.thrown {
                self.report(Problem::UnexpectedTag, self.tag_start, self.tag_end);
                self.doc.late_params.push(param);
                return false;
            }
            self.doc.params.push(param);
        }
        self.group = Group::Param;
        true
    }

    fn qualified_name(&mut self, reset: bool, modules: bool) -> Parsed<Option<TypeName>> {
        if reset {
            self.names.clear();
            self.lengths.clear();
        }
        let mut looks_for_module = false;
        let mut module = 0;
        let mut stop = false;
        let mut before = Tok::Error;
        let mut count = 0usize;
        loop {
            if stop {
                break;
            }
            let token = self.next_safely();
            match token {
                Tok::Identifier => {
                    if count % 2 != 0 {
                        break;
                    }
                    self.push_name(count == 0);
                    self.consume();
                    if modules && self.peek() == b'/' {
                        looks_for_module = true;
                    }
                }
                Tok::Dot => {
                    if count.is_multiple_of(2) {
                        return Err(Invalid);
                    }
                    self.consume();
                }
                Tok::Keyword if count == 0 => {
                    self.push_name(true);
                    self.consume();
                    break;
                }
                Tok::Divide if looks_for_module => {
                    if count.is_multiple_of(2) || module > 0 {
                        return Err(Invalid);
                    }
                    module = count.div_ceil(2);
                    self.consume();
                    looks_for_module = false;
                    if matches!(self.peek(), b' ' | b'\n') {
                        stop = true;
                    }
                }
                _ => {
                    if count == 0 {
                        self.last_name_end = self.names.last().map_or(0, |n| n.range.1);
                        return Ok(None);
                    }
                    if count.is_multiple_of(2) && !(before == Tok::Divide && module > 0) {
                        return Err(Invalid);
                    }
                    break;
                }
            }
            before = token;
            count += 1;
        }
        if self.token.is_some() {
            self.rescan();
        }
        self.last_name_end = self.names.last().map_or(0, |n| n.range.1);
        let size = self.lengths.last().copied().unwrap_or(0);
        let mut names = self.names[self.names.len() - size..].to_vec();
        let types = names.split_off(module.min(names.len()));
        if module > 0 && types.is_empty() {
            self.last_name_end += 1;
        }
        Ok(Some(TypeName {
            module: names,
            names: types,
            tag: (self.tag_start, self.tag_end),
        }))
    }

    fn reference(&mut self, modules: bool) -> bool {
        let position = self.position;
        let spaces = std::mem::replace(&mut self.spaces, false);
        let parsed = self.parse_reference(modules);
        self.spaces = spaces;
        match parsed {
            Ok(parsed) => parsed,
            Err(Invalid) => {
                self.report(Problem::InvalidReference, position, self.token_end());
                self.rescan();
                false
            }
        }
    }

    fn index_position(&self) -> usize {
        match self.index > self.line_end {
            true => self.line_end,
            false => self.index - 1,
        }
    }

    fn push_reference(&mut self, reference: Reference) -> bool {
        self.group = Group::See;
        self.doc.references.push(reference);
        true
    }

    fn parse_reference(&mut self, modules: bool) -> Parsed<bool> {
        let value = self.tag == Tag::Value;
        let mut ty: Option<TypeName> = None;
        let mut type_start = 0;
        while self.index < self.end + 1 {
            let previous = self.index;
            let token = self.next_safely();
            self.spaces = true;
            match token {
                Tok::String => {
                    if ty.is_some() {
                        break;
                    }
                    self.consume();
                    let start = self.token_start;
                    if value {
                        self.report(Problem::InvalidValueReference, start, self.token_end());
                        return Ok(false);
                    }
                    if self.ends_line(previous) {
                        return Ok(true);
                    }
                    self.report(Problem::UnexpectedText, self.position, self.line_end);
                    return Ok(false);
                }
                Tok::Less => {
                    if ty.is_some() {
                        break;
                    }
                    self.consume();
                    let start = self.token_start;
                    if self.href() {
                        self.consume();
                        if value {
                            let end = self.index_position();
                            self.report(Problem::InvalidValueReference, start, end);
                            return Ok(false);
                        }
                        if self.ends_line(previous) {
                            return Ok(true);
                        }
                        self.report(Problem::UnexpectedText, self.position, self.line_end);
                    } else if value {
                        let end = self.index_position();
                        self.report(Problem::InvalidValueReference, start, end);
                    }
                    return Ok(false);
                }
                Tok::Error => {
                    self.consume();
                    if self.current == b'#' {
                        return Ok(match self.parse_member(ty)? {
                            Some(reference) => self.push_reference(reference),
                            None => false,
                        });
                    }
                    let end = self.position.min(self.source.len());
                    let error = self.source[self.token_start..end].to_vec();
                    if error.first() == Some(&b'"') {
                        let letters = error[1..]
                            .iter()
                            .take_while(|c| c.is_ascii_alphabetic() || **c >= 0x80)
                            .count();
                        let url = self.tag == Tag::See && error[1 + letters..].starts_with(b"://");
                        let problem = match url {
                            true => Problem::InvalidUrlReference,
                            false => Problem::InvalidReference,
                        };
                        self.report(problem, self.token_start, self.token_end());
                        return Ok(false);
                    }
                    break;
                }
                Tok::Identifier if ty.is_none() => {
                    type_start = self.token_start;
                    ty = self.qualified_name(true, modules)?;
                }
                _ => break,
            }
        }
        let Some(ty) = ty else {
            self.rescan();
            if value {
                return Ok(true);
            }
            self.report(Problem::MissingReference, self.tag_start, self.tag_end);
            return Ok(false);
        };
        if self.last_name_end > 0 {
            self.index = self.last_name_end + 1;
            self.position = self.index;
        }
        self.token = None;
        if value {
            self.report(Problem::InvalidReference, type_start, self.line_end);
            return Ok(false);
        }
        let rest = &self.source[self.index..];
        if rest.starts_with(b"(") {
            self.report(Problem::MissingHash, type_start, self.line_end);
            return Ok(false);
        }
        if rest.starts_with(b"://") {
            self.report(Problem::InvalidUrlReference, type_start, self.line_end);
            return Ok(false);
        }
        if !self.space_or_end() {
            self.rescan();
            let end = self.malformed_end();
            self.report(Problem::MalformedReference, type_start, end);
            return Ok(false);
        }
        if self.tag == Tag::See {
            let mut ahead = self.index;
            while ahead < self.line_end && is_space(self.source[ahead]) {
                ahead += 1;
            }
            if ahead < self.line_end
                && (matches!(self.source[ahead], b'[' | b'{') || self.dotted_name(ahead))
            {
                self.rescan();
                let end = self.malformed_end();
                self.report(Problem::MalformedReference, type_start, end);
                return Ok(false);
            }
        }
        let range = ty.range();
        Ok(self.push_reference(Reference {
            receiver: Some(ty),
            target: Target::Type,
            range,
            member: type_start,
            value,
        }))
    }

    fn dotted_name(&self, start: usize) -> bool {
        let part = |i: usize| i < self.line_end && is_part(self.source[i]);
        let mut at = start;
        let mut dotted = false;
        while part(at) {
            at += 1;
        }
        while at < self.line_end && self.source[at] == b'.' {
            dotted = true;
            at += 1;
            if !part(at) {
                return false;
            }
            while part(at) {
                at += 1;
            }
        }
        dotted
    }

    fn ends_line(&mut self, text: usize) -> bool {
        if self.inline_started {
            return self.peek() == b'}';
        }
        let start = self.index;
        let mut previous = self.index;
        self.star = None;
        loop {
            match self.read() {
                b'\r' | b'\n' => {
                    self.index = previous;
                    return true;
                }
                0x0c | b' ' | b'\t' if self.star.is_none() => {}
                b'*' => self.star = Some(previous),
                b'/' if self.star.is_some_and(|s| s >= text) => return true,
                _ => break,
            }
            previous = self.index;
        }
        self.index = start;
        false
    }

    fn space_or_end(&mut self) -> bool {
        self.star = None;
        let start = self.index;
        match self.peek() {
            b'}' => return self.inline_started,
            c if is_space(c) => return true,
            _ => {}
        }
        let mut previous = self.index;
        loop {
            match self.read() {
                b'*' => self.star = Some(previous),
                b'/' if self.star.is_some_and(|s| s >= start) => return true,
                _ => {
                    self.index = start;
                    return false;
                }
            }
            previous = self.index;
        }
    }

    fn href(&mut self) -> bool {
        let spaces = std::mem::replace(&mut self.spaces, false);
        let comments = std::mem::replace(&mut self.skip_comments, true);
        let found = self.parse_href();
        self.skip_comments = comments;
        self.spaces = spaces;
        found.unwrap_or_default()
    }

    fn parse_href(&mut self) -> Option<bool> {
        let mut start = self.token_start;
        let first = self.read();
        if matches!(first, b'a' | b'A') {
            self.position = self.index;
            if matches!(self.next(), Ok(Tok::Identifier)) {
                self.consume();
                let named =
                    self.source[self.token_start..self.position].eq_ignore_ascii_case(b"href");
                if named && matches!(self.next(), Ok(Tok::Equal)) {
                    self.consume();
                    if matches!(self.next(), Ok(Tok::String)) {
                        self.consume();
                        while self.index < self.end {
                            for wanted in [Tok::Greater, Tok::Less] {
                                loop {
                                    match self.next() {
                                        Ok(token) if token == wanted => break,
                                        Ok(_) => {}
                                        Err(Invalid) => return self.invalid_href(start),
                                    }
                                    if self.position > self.end
                                        || self.current == b'@'
                                        || self.inline_started && self.current == b'}'
                                    {
                                        return self.invalid_href(start);
                                    }
                                    match wanted {
                                        Tok::Greater => self.token = None,
                                        _ => self.consume(),
                                    }
                                }
                                self.consume();
                            }
                            start = self.token_start;
                            let mut c = self.read();
                            if c == b'/' {
                                c = self.read();
                                if matches!(c, b'a' | b'A') {
                                    c = self.read();
                                    if c == b'>' {
                                        return Some(true);
                                    }
                                }
                            }
                            if is_space(c) {
                                break;
                            }
                        }
                    }
                }
            }
        }
        self.invalid_href(start)
    }

    fn invalid_href(&mut self, start: usize) -> Option<bool> {
        self.rescan();
        if self.tag != Tag::Value {
            self.report(Problem::InvalidHref, start, self.line_end);
        }
        None
    }

    fn parse_member(&mut self, receiver: Option<TypeName>) -> Parsed<Option<Reference>> {
        self.names.clear();
        self.lengths.clear();
        let mut start = self.token_start;
        self.member = start;
        if self.next()? == Tok::Identifier {
            if self.current == b'.' {
                self.qualified_name(true, false)?;
            } else {
                self.consume();
                self.push_name(true);
            }
            let spaces = std::mem::replace(&mut self.spaces, false);
            let previous = self.index;
            let parsed = match self.next() {
                Ok(Tok::LParen) => {
                    self.consume();
                    start = self.token_start;
                    match self.arguments(receiver, start) {
                        Ok(reference) => Ok(reference),
                        Err(Invalid) => {
                            let end = match self.position.saturating_sub(1) < self.line_end {
                                true => self.position - 1,
                                false => self.token_start,
                            };
                            let end = end.min(self.line_end);
                            self.report(Problem::InvalidArguments, start, end);
                            Ok(None)
                        }
                    }
                }
                Err(Invalid) => Err(Invalid),
                Ok(_) => {
                    self.index = previous;
                    self.position = previous;
                    self.token = None;
                    if self.space_or_end() {
                        let name = self.names[0].clone();
                        Ok(Some(Reference {
                            receiver,
                            range: name.range,
                            target: Target::Field(name),
                            member: self.member,
                            value: self.tag == Tag::Value,
                        }))
                    } else {
                        let end = self.malformed_end();
                        self.report(Problem::MalformedReference, start, end);
                        Ok(None)
                    }
                }
            };
            self.spaces = spaces;
            return parsed;
        }
        let end = self.token_end().saturating_sub(1).max(start);
        self.report(Problem::InvalidReference, start, end);
        self.rescan();
        Ok(None)
    }

    fn arguments(&mut self, receiver: Option<TypeName>, start: usize) -> Parsed<Option<Reference>> {
        let spaces = std::mem::replace(&mut self.spaces, false);
        let parsed = self.parse_arguments(receiver, start);
        self.spaces = spaces;
        parsed
    }

    fn parse_arguments(
        &mut self,
        receiver: Option<TypeName>,
        start: usize,
    ) -> Parsed<Option<Reference>> {
        let mut arguments = Vec::new();
        let mut modulo = 0;
        let mut count = 0;
        let mut named = false;
        while self.index < self.end + 1 {
            let ty = self.qualified_name(false, false)?;
            let first = modulo == 0;
            if first && count != 0 || !first && count % modulo != 0 {
                break;
            }
            let Some(ty) = ty else {
                if first && self.token == Some(Tok::RParen) {
                    if !self.space_or_end() {
                        let end = self.malformed_end();
                        self.report(Problem::MalformedReference, start, end);
                        return Ok(None);
                    }
                    self.line_started = true;
                    return Ok(self.method(receiver, arguments));
                }
                break;
            };
            count += 1;
            let mut dims = 0;
            let mut varargs = false;
            if self.next()? == Tok::LBracket {
                while self.next()? == Tok::LBracket {
                    self.consume();
                    if self.next()? != Tok::RBracket {
                        return Err(Invalid);
                    }
                    self.consume();
                    dims += 1;
                }
            } else if self.next()? == Tok::Ellipsis {
                dims = 1;
                self.consume();
                varargs = true;
            }
            if self.next()? == Tok::Identifier {
                self.consume();
                let place = match first {
                    true => count == 1,
                    false => count % modulo == 1,
                };
                if !place || !named && !first {
                    break;
                }
                named = true;
                count += 1;
            } else if named {
                break;
            }
            if first {
                modulo = count + 1;
            } else if count % modulo != modulo - 1 {
                break;
            }
            let token = self.next()?;
            let argument = Argument { ty, dims, varargs };
            if token == Tok::Comma {
                arguments.push(argument);
                self.consume();
                count += 1;
            } else if token == Tok::RParen {
                if !self.space_or_end() {
                    let end = self.malformed_end();
                    self.report(Problem::MalformedReference, start, end);
                    return Ok(None);
                }
                arguments.push(argument);
                self.consume();
                return Ok(self.method(receiver, arguments));
            } else {
                break;
            }
        }
        Err(Invalid)
    }

    fn method(
        &mut self,
        receiver: Option<TypeName>,
        arguments: Vec<Argument>,
    ) -> Option<Reference> {
        let length = self.lengths.first().copied().unwrap_or(1);
        let names = self.names[..length].to_vec();
        let last = names.last()?.clone();
        let end = self.position - 1;
        let (constructor, qualified) = match &receiver {
            None => (last.text == self.implicit, true),
            Some(ty) => {
                let same = ty.names.last().is_some_and(|n| n.text == last.text);
                let prefix = names[..length - 1]
                    .iter()
                    .zip(&ty.names)
                    .all(|(a, b)| a.text == b.text);
                (same, !same || ty.names.len() == 1 || prefix)
            }
        };
        if !qualified {
            let (start, end) = (names[0].range.0, last.range.1);
            self.report(Problem::InvalidMemberQualification, start, end);
            return None;
        }
        let start = match constructor {
            true => names[0].range.0,
            false => last.range.0,
        };
        Some(Reference {
            receiver,
            target: match constructor {
                true => Target::Constructor(names, arguments),
                false => Target::Method(last, arguments),
            },
            range: (start, end),
            member: self.member,
            value: self.tag == Tag::Value,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_tags_and_references_are_separated() {
        let doc = parse(
            "/**\n * Text {@link java.util.List#add(Object)}.\n * @param <T> type\n * @param a first\n * @throws Error never\n * @see #next\n * @return it\n */",
            "Owner",
            21,
        );
        assert_eq!(doc.problems, []);
        assert_eq!(doc.type_params[0].name.text, "T");
        assert_eq!(doc.params[0].name.text, "a");
        assert_eq!(doc.throws[0].names[0].text, "Error");
        assert_eq!(doc.references.len(), 2);
        assert_eq!(doc.returns.map(|(_, empty)| empty), Some(false));
    }

    #[test]
    fn every_truncated_comment_is_parsed() {
        let text = "/** a {@link B#c(int[] x, d.E...) f} {@code {x} @y} {@value #z}\n * @param <T> t\n * @param é u @v\n * @throws a.b.C x\n * @see <a href=\"u\">v</a>\n * @see \"text\n * @uses x/y.Z\n * @return {@inheritDoc}{@snippet : {}\n } @# @ 'q' .1 /* */";
        for (end, _) in text.char_indices().skip(4) {
            parse(&format!("{}*/", &text[..end]), "B", 21);
            let start = text[..end].char_indices().rev().nth(20).map_or(0, |c| c.0);
            parse(&format!("/**{}*/", &text[start..end]), "B", 11);
        }
    }
}
