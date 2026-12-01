use merapi_diag::Diagnostic;
use merapi_span::{FileId, Span, TextRange, TextSize};
use merapi_syntax::SyntaxKind::*;
use merapi_syntax::{SyntaxKind, SyntaxNode, SyntaxToken};
use rustc_hash::FxHashMap;

struct Doc {
    pos: TextSize,
    before: usize,
    line_end: TextSize,
    line: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Clear,
    Save,
    Attach,
}

struct Event {
    token: usize,
    kind: Kind,
    seq: usize,
    decl: usize,
}

struct Decl {
    dc: Option<usize>,
    start: TextSize,
}

struct Scan {
    tokens: Vec<SyntaxToken>,
    index: FxHashMap<TextSize, usize>,
    docs: Vec<Doc>,
    decls: Vec<Decl>,
    events: Vec<Event>,
}

fn is_decl(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        CLASS_DECL
            | INTERFACE_DECL
            | ENUM_DECL
            | RECORD_DECL
            | ANNOTATION_TYPE_DECL
            | METHOD_DECL
            | CONSTRUCTOR_DECL
            | COMPACT_CONSTRUCTOR_DECL
            | FIELD_DECL
            | ENUM_CONSTANT
    )
}

fn is_statement(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        ASSERT_STMT
            | BLOCK
            | BREAK_STMT
            | CONTINUE_STMT
            | DO_STMT
            | EMPTY_STMT
            | EXPR_STMT
            | FOREACH_STMT
            | FOR_STMT
            | IF_STMT
            | LABELED_STMT
            | RETURN_STMT
            | SWITCH_STMT
            | SYNCHRONIZED_STMT
            | THROW_STMT
            | TRY_STMT
            | WHILE_STMT
            | YIELD_STMT
            | LOCAL_VAR_DECL
            | CLASS_DECL
            | INTERFACE_DECL
            | ENUM_DECL
            | RECORD_DECL
    )
}

impl Scan {
    fn first(&self, node: &SyntaxNode) -> Option<usize> {
        node.descendants_with_tokens()
            .filter_map(|e| e.into_token())
            .find(|t| !t.kind().is_trivia())
            .and_then(|t| self.index.get(&t.text_range().start()).copied())
    }

    fn last(&self, node: &SyntaxNode) -> Option<usize> {
        let mut last = None;
        for t in node
            .descendants_with_tokens()
            .filter_map(|e| e.into_token())
            .filter(|t| !t.kind().is_trivia())
        {
            last = Some(t.text_range().start());
        }
        last.and_then(|p| self.index.get(&p).copied())
    }

    fn token_of(&self, t: &SyntaxToken) -> Option<usize> {
        self.index.get(&t.text_range().start()).copied()
    }

    fn event(&mut self, token: usize, kind: Kind, decl: usize) {
        let seq = self.events.len();
        self.events.push(Event {
            token,
            kind,
            seq,
            decl,
        });
    }

    fn clear(&mut self, token: Option<usize>) {
        if let Some(t) = token {
            self.event(t, Kind::Clear, 0);
        }
    }

    fn save(&mut self, token: Option<usize>, decl: usize) {
        if let Some(t) = token {
            self.event(t, Kind::Save, decl);
        }
    }

    fn statements_in(&mut self, container: &SyntaxNode) {
        for child in container.children() {
            if is_statement(child.kind()) {
                let first = self.first(&child);
                self.clear(first);
                let after = self.last(&child).map(|l| l + 1);
                self.clear(after);
            }
        }
    }

    fn walk(&mut self, node: &SyntaxNode) {
        let kind = node.kind();
        if kind == BLOCK {
            let open = node
                .children_with_tokens()
                .filter_map(|e| e.into_token())
                .find(|t| t.kind() == L_BRACE)
                .and_then(|t| self.token_of(&t));
            self.clear(open.map(|o| o + 1));
            self.statements_in(node);
            if let Some(close) = self.last(node) {
                self.clear(Some(close));
            }
        }
        if matches!(kind, SWITCH_GROUP | SWITCH_RULE) {
            self.statements_in(node);
        }
        if kind == INITIALIZER {
            let first_block = node.children().find(|c| c.kind() == BLOCK);
            if let Some(b) = first_block {
                let open = self.first(&b);
                self.clear(open);
            }
        }
        if kind == CLASS_BODY
            && node
                .parent()
                .is_some_and(|p| p.kind() != CLASS_DECL && p.kind() != ENUM_CONSTANT)
        {
            let open = self.first(node);
            self.clear(open);
        }
        if is_decl(kind) {
            let d = self.decls.len();
            let first = self.first(node);
            let dc = first.and_then(|f| self.docs.iter().rposition(|doc| doc.before == f));
            let start = node
                .descendants_with_tokens()
                .filter_map(|e| e.into_token())
                .find(|t| !t.kind().is_trivia())
                .map(|t| t.text_range().start())
                .unwrap_or_else(|| node.text_range().start());
            self.decls.push(Decl { dc, start });
            match kind {
                CLASS_DECL | INTERFACE_DECL | ENUM_DECL | RECORD_DECL | ANNOTATION_TYPE_DECL => {
                    let body = node
                        .children()
                        .find(|c| matches!(c.kind(), CLASS_BODY | ENUM_BODY));
                    let open = body.and_then(|b| self.first(&b));
                    self.save(open, d);
                }
                METHOD_DECL | CONSTRUCTOR_DECL | COMPACT_CONSTRUCTOR_DECL => {
                    let mut at = node
                        .children()
                        .find(|c| c.kind() == BLOCK)
                        .and_then(|b| self.first(&b));
                    if at.is_none() {
                        at = node
                            .children_with_tokens()
                            .filter_map(|e| e.into_token())
                            .find(|t| matches!(t.kind(), DEFAULT_KW | SEMICOLON))
                            .and_then(|t| self.token_of(&t));
                    }
                    self.save(at, d);
                }
                FIELD_DECL => {
                    let declarators: Vec<SyntaxNode> = node
                        .children()
                        .filter(|c| c.kind() == VARIABLE_DECLARATOR)
                        .collect();
                    for v in &declarators {
                        let name_end = v
                            .children_with_tokens()
                            .filter_map(|e| e.into_token())
                            .filter(|t| !t.kind().is_trivia())
                            .take_while(|t| t.kind() != EQ)
                            .last()
                            .and_then(|t| self.token_of(&t));
                        self.save(name_end.map(|n| n + 1), d);
                    }
                }
                ENUM_CONSTANT => {
                    let name = node
                        .children_with_tokens()
                        .filter_map(|e| e.into_token())
                        .find(|t| t.kind() == IDENT)
                        .and_then(|t| self.token_of(&t));
                    self.save(name.map(|n| n + 1), d);
                }
                _ => {}
            }
            for child in node.children() {
                self.walk(&child);
            }
            let end = self.last(node).map(|l| l + 1).unwrap_or(self.tokens.len());
            let end = if kind == FIELD_DECL {
                end.saturating_sub(1)
            } else {
                end
            };
            self.event(end, Kind::Attach, d);
            return;
        }
        for child in node.children() {
            self.walk(&child);
        }
    }
}

pub fn dangling_doc_comments(
    file: FileId,
    root: &SyntaxNode,
    by_position: bool,
) -> Vec<Diagnostic> {
    let mut tokens = Vec::new();
    let mut docs: Vec<Doc> = Vec::new();
    let mut pending_line: Option<(TextSize, TextSize)> = None;
    let text = root.text().to_string();
    let bytes = text.as_bytes();
    let mut starts = vec![0usize];
    for (i, &b) in bytes.iter().enumerate() {
        if b == b'\n' || (b == b'\r' && bytes.get(i + 1) != Some(&b'\n')) {
            starts.push(i + 1);
        }
    }
    let line_of = |p: TextSize| starts.partition_point(|&s| s <= usize::from(p)) - 1;
    for t in root
        .descendants_with_tokens()
        .filter_map(|e| e.into_token())
    {
        match t.kind() {
            DOC_COMMENT if t.text() != "/**/" => {
                if let Some((p, e)) = pending_line.take() {
                    docs.push(Doc {
                        pos: p,
                        before: tokens.len(),
                        line_end: e,
                        line: true,
                    });
                }
                docs.push(Doc {
                    pos: t.text_range().start(),
                    before: tokens.len(),
                    line_end: t.text_range().end(),
                    line: false,
                });
            }
            DOC_LINE_COMMENT => {
                let start = t.text_range().start();
                match pending_line {
                    Some((p, e)) if line_of(start) == line_of(e) + 1 => {
                        pending_line = Some((p, t.text_range().end()));
                    }
                    Some((p, e)) => {
                        docs.push(Doc {
                            pos: p,
                            before: tokens.len(),
                            line_end: e,
                            line: true,
                        });
                        pending_line = Some((start, t.text_range().end()));
                    }
                    None => pending_line = Some((start, t.text_range().end())),
                }
            }
            WHITESPACE => {}
            k if k.is_trivia() => {
                if let Some((p, e)) = pending_line.take() {
                    docs.push(Doc {
                        pos: p,
                        before: tokens.len(),
                        line_end: e,
                        line: true,
                    });
                }
            }
            _ => {
                if let Some((p, e)) = pending_line.take() {
                    docs.push(Doc {
                        pos: p,
                        before: tokens.len(),
                        line_end: e,
                        line: true,
                    });
                }
                tokens.push(t);
            }
        }
    }
    if docs.is_empty() {
        return Vec::new();
    }
    let index = tokens
        .iter()
        .enumerate()
        .map(|(i, t)| (t.text_range().start(), i))
        .collect();
    let mut scan = Scan {
        tokens,
        index,
        docs,
        decls: Vec::new(),
        events: Vec::new(),
    };
    scan.walk(root);
    let mut events = std::mem::take(&mut scan.events);
    events.sort_by_key(|e| (e.token, e.kind, e.seq));
    let mut next = 0usize;
    let mut saved: FxHashMap<Option<usize>, Vec<usize>> = FxHashMap::default();
    let mut out = Vec::new();
    for e in events {
        match e.kind {
            Kind::Attach => {
                let decl = &scan.decls[e.decl];
                if let Some(list) = saved.remove(&decl.dc) {
                    for c in list {
                        let doc = &scan.docs[c];
                        let shebang =
                            doc.line && doc.pos == TextSize::from(0) && line_of(doc.line_end) == 0;
                        if shebang {
                            continue;
                        }
                        let mut d = Diagnostic::warning(crate::lint_messages::DANGLING_DOC_COMMENT)
                            .lint("dangling-doc-comments")
                            .at(Span::new(file, TextRange::empty(doc.pos)));
                        d.secondary.push(merapi_diag::Label {
                            span: Span::new(file, TextRange::empty(decl.start)),
                            message: None,
                        });
                        out.push(d);
                    }
                }
            }
            Kind::Clear | Kind::Save => {
                let mut taken = Vec::new();
                while next < scan.docs.len() && scan.docs[next].before <= e.token {
                    taken.push(next);
                    next += 1;
                }
                if e.kind == Kind::Save {
                    let dc = scan.decls[e.decl].dc;
                    let trivial = taken.is_empty() || (taken.len() == 1 && Some(taken[0]) == dc);
                    if !trivial {
                        let list: Vec<usize> =
                            taken.into_iter().filter(|c| Some(*c) != dc).collect();
                        saved.insert(dc, list);
                    }
                }
            }
        }
    }
    if by_position {
        out.sort_by_key(|d| d.primary.as_ref().map(|l| l.span.range.start()));
    }
    out
}
