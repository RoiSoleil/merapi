use std::cell::Cell;

use merapi_diag::Diagnostic;
use merapi_span::{FileId, Span, TextRange, TextSize};
use merapi_syntax::SyntaxKind::*;
use merapi_syntax::{SyntaxKind, SyntaxNode, SyntaxToken};
use rustc_hash::{FxHashMap, FxHashSet};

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
    key: TextSize,
}

struct Scan {
    tokens: Vec<SyntaxToken>,
    index: FxHashMap<TextSize, usize>,
    docs: Vec<Doc>,
    decls: Vec<Decl>,
    events: Vec<Event>,
    legacy: bool,
    peeked: FxHashSet<usize>,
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

fn is_identifier(kind: SyntaxKind) -> bool {
    kind == IDENT || kind.is_contextual_keyword()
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

    fn doc_before(&self, token: usize) -> Option<usize> {
        let end = self.docs.partition_point(|doc| doc.before <= token);
        end.checked_sub(1)
            .filter(|&doc| self.docs[doc].before == token)
    }

    fn has_doc_after_token_of(&self, node: &SyntaxNode) -> bool {
        let range = node.text_range();
        let next = self.docs.partition_point(|doc| doc.pos < range.start());
        self.docs.get(next).is_some_and(|doc| {
            doc.before > 0 && self.tokens[doc.before - 1].text_range().start() < range.end()
        })
    }

    fn token_kind(&self, at: usize) -> SyntaxKind {
        self.tokens.get(at).map_or(SyntaxKind::ERROR, |t| t.kind())
    }

    fn peek(&mut self, from: usize, to: usize) {
        self.peeked.extend(from + 1..=to);
    }

    fn starts_with_identifier(&self, node: &SyntaxNode) -> Option<usize> {
        self.first(node)
            .filter(|&f| is_identifier(self.token_kind(f)))
    }

    fn look_ahead(&mut self, node: &SyntaxNode) {
        match node.kind() {
            NAME_EXPR | LAMBDA_EXPR | CAST_EXPR | PAREN_EXPR
                if !self.has_doc_after_token_of(node) => {}
            NAME_EXPR | LOCAL_VAR_DECL | RESOURCE => {
                if let Some(first) = self.starts_with_identifier(node) {
                    self.peek(first, first + 1);
                }
            }
            LAMBDA_EXPR | CAST_EXPR | PAREN_EXPR => {
                let Some(first) = self.first(node) else {
                    return;
                };
                if self.token_kind(first) == L_PAREN {
                    self.peek(first, self.analyze_parens(first));
                } else {
                    self.peek(first, first + 1);
                }
            }
            RECORD_DECL | MODIFIERS => {
                let keywords: Vec<SyntaxToken> = node
                    .children_with_tokens()
                    .filter_map(|e| e.into_token())
                    .filter(|t| matches!(t.kind(), RECORD_KW | SEALED_KW | NON_SEALED_KW))
                    .collect();
                for keyword in keywords {
                    if let Some(at) = self.token_of(&keyword) {
                        let annotated =
                            keyword.kind() == SEALED_KW && self.token_kind(at + 1) == AT;
                        self.peek(at, at + 1 + usize::from(annotated));
                    }
                }
            }
            ENUM_BODY => {
                let name = node.parent().and_then(|p| {
                    p.children_with_tokens()
                        .filter_map(|e| e.into_token())
                        .find(|t| is_identifier(t.kind()))
                });
                for member in node.children() {
                    if let Some(first) = self.starts_with_identifier(&member)
                        && name
                            .as_ref()
                            .is_none_or(|n| n.text() != self.tokens[first].text())
                    {
                        self.peek(first, first + 1);
                    }
                }
            }
            _ => {}
        }
    }

    fn analyze_parens(&self, open: usize) -> usize {
        let furthest = Cell::new(open);
        let kind = |at: usize| {
            furthest.set(furthest.get().max(at));
            self.token_kind(at)
        };
        let named =
            |k: SyntaxKind| is_identifier(k) || matches!(k, UNDERSCORE | ASSERT_KW | ENUM_KW);
        let mut depth = 0;
        let mut typed = false;
        let mut at = open;
        loop {
            let k = kind(at);
            match k {
                COMMA => typed = true,
                EXTENDS_KW | SUPER_KW | DOT | AMP => {}
                QUESTION => typed |= matches!(kind(at + 1), EXTENDS_KW | SUPER_KW),
                BYTE_KW | SHORT_KW | INT_KW | LONG_KW | FLOAT_KW | DOUBLE_KW | BOOLEAN_KW
                | CHAR_KW | VOID_KW => {
                    let next = kind(at + 1);
                    if next == R_PAREN || named(next) {
                        break;
                    }
                }
                L_PAREN => {
                    if at != open || kind(at + 1) == R_PAREN {
                        break;
                    }
                }
                R_PAREN => {
                    if !typed {
                        kind(at + 1);
                    }
                    break;
                }
                AT => {
                    typed = true;
                    at += 1;
                    while kind(at + 1) == DOT {
                        at += 2;
                    }
                    if kind(at + 1) == L_PAREN {
                        let mut nesting = 0;
                        while at < self.tokens.len() {
                            at += 1;
                            match kind(at) {
                                L_PAREN => nesting += 1,
                                R_PAREN => nesting -= 1,
                                _ => {}
                            }
                            if nesting == 0 {
                                break;
                            }
                        }
                    }
                }
                L_BRACK => {
                    if kind(at + 1) != R_BRACK {
                        break;
                    }
                    let next = kind(at + 2);
                    if named(next) || matches!(next, R_PAREN | AMP) {
                        break;
                    }
                    typed = true;
                    at += 1;
                }
                LT => depth += 1,
                GT | SHR | USHR => {
                    depth -= match k {
                        GT => 1,
                        SHR => 2,
                        _ => 3,
                    };
                    if depth < 0 {
                        break;
                    }
                    if depth == 0 {
                        let next = kind(at + 1);
                        if matches!(next, R_PAREN | AMP | ELLIPSIS)
                            || named(next)
                                && (kind(at + 2) == COMMA
                                    || kind(at + 2) == R_PAREN && kind(at + 3) == ARROW)
                        {
                            break;
                        }
                        typed = true;
                    }
                }
                k if named(k) => {
                    let next = kind(at + 1);
                    if named(next) || next == R_PAREN && kind(at + 2) == ARROW {
                        break;
                    }
                    typed = false;
                }
                _ => break,
            }
            at += 1;
        }
        furthest.get()
    }

    fn local_variables(&mut self, node: &SyntaxNode) {
        let Some(first) = self.first(node) else {
            return;
        };
        let start = self.tokens[first].text_range().start();
        let dc = node
            .parent()
            .filter(|p| !matches!(p.kind(), FOR_INIT | FOREACH_STMT) && node.kind() != RESOURCE)
            .and_then(|_| self.doc_before(first));
        for (i, v) in node
            .children()
            .filter(|c| c.kind() == VARIABLE_DECLARATOR)
            .enumerate()
        {
            let key = v.text_range().start();
            if i == 0 && dc.is_some() {
                self.decls.push(Decl { dc, start, key });
                self.save(self.first(&v), self.decls.len() - 1);
            }
            self.decls.push(Decl {
                dc: None,
                start,
                key,
            });
            let d = self.decls.len() - 1;
            self.save(self.name_end(&v), d);
            if let Some(end) = self.last(&v) {
                self.event(end + 1, Kind::Attach, d);
            }
        }
    }

    fn name_end(&self, declarator: &SyntaxNode) -> Option<usize> {
        declarator
            .children_with_tokens()
            .filter_map(|e| e.into_token())
            .filter(|t| !t.kind().is_trivia())
            .take_while(|t| t.kind() != EQ)
            .last()
            .and_then(|t| self.token_of(&t))
            .map(|n| n + 1)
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
            && node.parent().is_some_and(|p| match self.legacy {
                true => p.kind() == NEW_EXPR,
                false => p.kind() != CLASS_DECL && p.kind() != ENUM_CONSTANT,
            })
        {
            let open = self.first(node);
            self.clear(open);
        }
        if self.legacy {
            self.look_ahead(node);
        }
        if self.legacy && matches!(kind, LOCAL_VAR_DECL | RESOURCE) {
            self.local_variables(node);
        }
        if is_decl(kind) {
            let d = self.decls.len();
            let first = self.first(node);
            let dc = first.and_then(|f| self.doc_before(f));
            let start = node
                .descendants_with_tokens()
                .filter_map(|e| e.into_token())
                .find(|t| !t.kind().is_trivia())
                .map(|t| t.text_range().start())
                .unwrap_or_else(|| node.text_range().start());
            self.decls.push(Decl {
                dc,
                start,
                key: start,
            });
            let mut attached = Vec::new();
            let mut last_decl = d;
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
                    for (i, v) in declarators.iter().enumerate() {
                        let d = if self.legacy {
                            self.decls.push(Decl {
                                dc,
                                start,
                                key: v.text_range().start(),
                            });
                            self.decls.len() - 1
                        } else {
                            d
                        };
                        self.save(self.name_end(v), d);
                        if self.legacy && i + 1 < declarators.len() {
                            attached.push((self.last(v).map(|l| l + 1), d));
                        } else if self.legacy {
                            last_decl = d;
                        }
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
            for (token, d) in attached {
                if let Some(t) = token {
                    self.event(t, Kind::Attach, d);
                }
            }
            self.event(end, Kind::Attach, last_decl);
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
    legacy: bool,
) -> Vec<(TextSize, Diagnostic)> {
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
        legacy,
        peeked: FxHashSet::default(),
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
                        out.push((decl.key, d));
                    }
                }
            }
            Kind::Clear | Kind::Save => {
                let mut taken = Vec::new();
                while next < scan.docs.len() && scan.docs[next].before <= e.token {
                    if !scan.peeked.contains(&scan.docs[next].before) {
                        taken.push(next);
                    }
                    next += 1;
                }
                if e.kind == Kind::Save {
                    let dc = scan.decls[e.decl].dc;
                    let trivial = taken.is_empty() || (taken.len() == 1 && Some(taken[0]) == dc);
                    if !trivial {
                        let mut list: Vec<usize> =
                            taken.into_iter().filter(|c| Some(*c) != dc).collect();
                        if legacy {
                            list.sort_by_key(|&c| (scan.docs[c].before, std::cmp::Reverse(c)));
                        }
                        saved.insert(dc, list);
                    }
                }
            }
        }
    }
    out
}
