use super::modifiers::{DEFAULT, FINAL, bodiless, declared_modifier};
use super::rules::{Action, action};
use super::scan::{Comment, Running, Scanner, Source, Stack};
use super::tables::{ACCEPT_ACTION, ERROR_ACTION, NUM_RULES, START_STATE, Tables};
use super::token::{self as t, Token};

const INVALID: Token = -1;
const MAX_TYPE_DEPTH: usize = 256;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum TypeKind {
    Class,
    Interface,
    Enum,
    Annotation,
    Record,
}

#[derive(Clone, Copy, Default)]
struct Value {
    start: i32,
    end: i32,
    empty: bool,
    symbol: i32,
    modifiers: u8,
    void: bool,
    array: bool,
    declared: Option<usize>,
}

#[derive(Clone, Debug)]
pub struct Type {
    kind: TypeKind,
    anonymous: bool,
    local: bool,
    constant_body: bool,
    start: i32,
    end: i32,
    pub declared_start: i32,
    pub declared_end: i32,
    body_start: i32,
    body_end: i32,
    parameters: Option<i32>,
    superclass: Option<i32>,
    interfaces: Option<i32>,
    permits: Option<i32>,
}

#[derive(Clone, Debug)]
pub struct Method {
    pub constructor: bool,
    pub untyped: bool,
    pub annotation: bool,
    pub semicolon: bool,
    modifiers: u8,
    in_interface: bool,
    pub parameters: Vec<(i32, i32)>,
    pub start: i32,
    pub name_end: i32,
    pub end: i32,
    pub declared_start: i32,
    pub declared_end: i32,
    pub body_start: i32,
    pub body_end: i32,
}

impl Method {
    pub fn bodiless(&self) -> bool {
        bodiless(self.modifiers, self.in_interface)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum FieldKind {
    Field,
    Constant,
    Initializer,
}

#[derive(Clone, Debug)]
pub struct Field {
    kind: FieldKind,
    modifiers: u8,
    void: bool,
    array: bool,
    initialized: bool,
    initialization_end: i32,
    start: i32,
    end: i32,
    pub declared_start: i32,
    pub declared_end: i32,
    pub body_start: i32,
    pub body_end: i32,
}

#[derive(Clone, Copy, Debug)]
struct Span {
    start: i32,
    end: i32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Unit,
    Module,
    Type(usize),
    Method(usize),
    Field(usize),
    Initializer(usize),
    Block(usize),
    Local(usize),
    Annotation(usize),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AnnotationKind {
    Marker,
    Normal,
    Single,
}

struct Pending {
    start: i32,
    done: bool,
    name_end: i32,
    kind: AnnotationKind,
    value_end: i32,
    named: bool,
    equal_end: i32,
}

struct Element {
    kind: Kind,
    parent: Option<usize>,
    balance: i32,
    open: bool,
    lambdas: i32,
    completed: bool,
    pending: Vec<usize>,
    modified: bool,
    modifiers_start: i32,
    attached: Option<i32>,
    members: Vec<usize>,
    methods: Vec<usize>,
    fields: Vec<usize>,
    body: Option<usize>,
    body_end: i32,
    in_constants: bool,
    parameters: Option<(i32, i32)>,
    incomplete: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ItemKind {
    Parameter,
    Component,
    Listed,
}

#[derive(Clone, Copy)]
struct Item {
    kind: ItemKind,
    start: i32,
    end: i32,
    modifiers: u8,
    void: bool,
}

#[derive(Clone, Copy)]
enum Variable {
    Field(usize),
    Local,
}

pub struct Recovery<'s> {
    src: &'s Source<'s>,
    tables: &'static Tables,
    scanner: Scanner<'s>,
    stack: Stack,
    values: Vec<Value>,
    token: Token,
    first: Token,
    diet: i32,
    pub types: Vec<Type>,
    pub methods: Vec<Method>,
    pub fields: Vec<Field>,
    spans: Vec<Span>,
    annotations: Vec<Pending>,
    elements: Vec<Element>,
    element: usize,
    restart: bool,
    pub fault: Option<(u32, u32)>,
    check_point: i32,
    last_ignored: Token,
    next_ignored: Token,
    ignore_opening: bool,
    ignore_closing: bool,
    end_position: i32,
    end_statement: i32,
    right_paren: i32,
    left_paren: i32,
    brace_start: i32,
    brace_end: i32,
    after_brace: i32,
    static_start: i32,
    items: Vec<Item>,
    parameters: Vec<(i32, i32)>,
    components: bool,
    modifiers: u8,
    modifiers_start: i32,
    annotation_start: i32,
    type_annotation: bool,
    comments: Vec<Comment>,
    nested: Vec<i32>,
    variables: Vec<Vec<Variable>>,
    header_type: Option<usize>,
    header_method: Option<usize>,
    unit_end: i32,
}

pub struct TypeRegion {
    pub start: i32,
    pub end: i32,
    pub members: Vec<(i32, i32, bool)>,
}

pub enum Member {
    Method(usize),
    Initializer(usize),
}

impl<'s> Recovery<'s> {
    pub fn new(src: &'s Source<'s>) -> Recovery<'s> {
        let mut recovery = Recovery {
            src,
            tables: src.tables,
            scanner: Scanner::new(src, 0, src.end()),
            stack: Stack::new(),
            values: Vec::new(),
            token: t::NONE,
            first: t::PLUS_PLUS,
            diet: 0,
            types: Vec::new(),
            methods: Vec::new(),
            fields: Vec::new(),
            spans: Vec::new(),
            annotations: Vec::new(),
            elements: Vec::new(),
            element: 0,
            restart: false,
            fault: None,
            check_point: 0,
            last_ignored: INVALID,
            next_ignored: INVALID,
            ignore_opening: false,
            ignore_closing: false,
            end_position: 0,
            end_statement: 0,
            right_paren: 0,
            left_paren: 0,
            brace_start: 0,
            brace_end: 0,
            after_brace: 0,
            static_start: 0,
            items: Vec::new(),
            parameters: Vec::new(),
            components: false,
            modifiers: 0,
            modifiers_start: -1,
            annotation_start: -1,
            type_annotation: false,
            comments: Vec::new(),
            nested: vec![0],
            variables: vec![Vec::new()],
            header_type: None,
            header_method: None,
            unit_end: src.end() as i32 - 1,
        };
        recovery.create(Kind::Unit, None, 0);
        recovery
    }

    pub fn run(&mut self) {
        while self.resume() && !self.src.exhausted() {
            if self.parse() {
                break;
            }
        }
        self.update_unit();
        self.name_constructors();
    }

    fn text(&self, start: i32, end: i32) -> &'s str {
        let range = start.max(0) as usize..(end + 1).max(0) as usize;
        self.src.text.get(range).unwrap_or("")
    }

    fn name_constructors(&mut self) {
        for e in 0..self.elements.len() {
            let Kind::Type(id) = self.elements[e].kind else {
                continue;
            };
            let name = self.text(self.types[id].start, self.types[id].end);
            for i in 0..self.elements[e].methods.len() {
                if let Kind::Method(m) = self.elements[self.elements[e].methods[i]].kind {
                    let method = &self.methods[m];
                    let own = self.text(method.start, method.name_end);
                    let named = !self.types[id].anonymous && own == name;
                    self.methods[m].untyped = self.methods[m].constructor && !named;
                    self.methods[m].constructor &= named;
                    self.methods[m].in_interface = matches!(
                        self.types[id].kind,
                        TypeKind::Interface | TypeKind::Annotation
                    );
                }
            }
        }
    }

    pub fn regions(&self) -> Vec<TypeRegion> {
        let mut regions = Vec::new();
        for element in &self.elements {
            let Kind::Type(id) = element.kind else {
                continue;
            };
            let ty = &self.types[id];
            if ty.local || ty.kind == TypeKind::Enum || ty.body_end < ty.body_start {
                continue;
            }
            let inner = [&element.members, &element.fields, &element.methods];
            let mut members: Vec<(i32, i32, bool)> = inner
                .into_iter()
                .flatten()
                .filter_map(|&e| match self.elements[e].kind {
                    Kind::Type(id) => {
                        let ty = &self.types[id];
                        Some((ty.declared_start, ty.declared_end, false))
                    }
                    Kind::Method(id) => {
                        let method = &self.methods[id];
                        Some((method.declared_start, method.declared_end, false))
                    }
                    Kind::Field(id) => {
                        let field = &self.fields[id];
                        Some((field.declared_start, field.declared_end, true))
                    }
                    Kind::Initializer(id) => {
                        let field = &self.fields[id];
                        Some((field.declared_start, field.declared_end, false))
                    }
                    _ => None,
                })
                .collect();
            members.sort();
            regions.push(TypeRegion {
                start: ty.body_start,
                end: ty.body_end,
                members,
            });
        }
        regions
    }

    pub fn members(&self) -> Vec<Member> {
        let mut out = Vec::new();
        for &e in &self.elements[0].members {
            self.collect(e, &mut out, 0);
        }
        out
    }

    fn collect(&self, e: usize, out: &mut Vec<Member>, depth: usize) {
        let Kind::Type(id) = self.elements[e].kind else {
            return;
        };
        if depth >= MAX_TYPE_DEPTH || self.types[id].local {
            return;
        }
        for &m in &self.elements[e].members {
            self.collect(m, out, depth + 1);
        }
        for &m in &self.elements[e].methods {
            if let Kind::Method(id) = self.elements[m].kind {
                out.push(Member::Method(id));
            }
        }
        for &f in &self.elements[e].fields {
            if let Kind::Initializer(id) = self.elements[f].kind {
                out.push(Member::Initializer(id));
            }
        }
    }

    fn line(&self, pos: i32) -> usize {
        self.src.line(pos.max(0) as u32)
    }

    fn line_end_before(&self, position: i32) -> i32 {
        let line = self.line(position);
        if line < 1 {
            return position;
        }
        let Some(end) = self.src.newline(line - 1).map(|n| n as i32) else {
            return position;
        };
        let blank = self.src.text.as_bytes()[(end + 1) as usize..position.max(end + 1) as usize]
            .iter()
            .all(|b| matches!(b, b' ' | b'\t'));
        if blank { end } else { position }
    }

    fn resume(&mut self) -> bool {
        self.restart = false;
        self.update_from_parser(self.element);
        self.check_token();
        self.values.clear();
        self.nested = vec![0];
        self.variables = vec![Vec::new()];
        self.static_start = 0;
        self.items.clear();
        self.parameters.clear();
        self.components = false;
        self.header_type = None;
        self.header_method = None;
        self.reset_modifiers();
        if !self.move_check_point() {
            return false;
        }
        let constants = self
            .enclosing(self.element, |k| matches!(k, Kind::Type(_)))
            .is_some_and(|e| self.elements[e].in_constants);
        self.first = match constants {
            true => t::NOT,
            false => t::UNSIGNED_RIGHT_SHIFT,
        };
        self.scanner.without_context();
        self.diet = 0;
        true
    }

    fn move_check_point(&mut self) -> bool {
        let mut pos = self.check_point.max(0) as u32;
        self.scanner.seek(pos);
        self.scanner.diet = false;
        if self.restart {
            self.last_ignored = INVALID;
            return true;
        }
        self.last_ignored = self.next_ignored;
        loop {
            self.scanner.forget();
            let read = self.scanner.next(&Running(self.tables, &self.stack));
            self.scanner.forget();
            match read {
                Ok(token) => {
                    self.next_ignored = token;
                    break;
                }
                Err(()) => pos = self.scanner.end,
            }
        }
        if self.next_ignored == t::EOF && self.token == t::EOF {
            return false;
        }
        if self.check_point == self.scanner.end as i32 && self.next_ignored != t::EOF {
            return false;
        }
        self.check_point = self.scanner.end as i32;
        self.scanner.seek(pos);
        self.comments.clear();
        true
    }

    fn read(&mut self) {
        match self.scanner.next(&Running(self.tables, &self.stack)) {
            Ok(token) => self.token = token,
            Err(()) => {
                let place = (self.scanner.start, self.scanner.end);
                self.fault.get_or_insert(place);
                self.check_point = self.scanner.end as i32;
                self.token = t::NONE;
                self.restart = true;
            }
        }
        if self.token != t::EOF {
            self.comments.extend(self.scanner.comments());
        }
    }

    fn parse(&mut self) -> bool {
        let tables = self.tables;
        let mut act = START_STATE;
        self.token = self.first;
        self.stack.top = -1;
        self.stack.unstacked = ERROR_ACTION;
        loop {
            self.src.tick(1);
            self.stack.push(act);
            act = tables.t_action(act, self.token);
            self.stack.unstacked = act;
            if act == ERROR_ACTION || self.restart || self.src.exhausted() {
                return false;
            }
            if act <= NUM_RULES {
                self.stack.top -= 1;
            } else if act == ACCEPT_ACTION {
                return true;
            } else {
                self.consume_token();
                self.check_token();
                self.read();
                if act < ACCEPT_ACTION {
                    continue;
                }
                act -= ERROR_ACTION;
                self.stack.unstacked = act;
            }
            loop {
                self.stack.top -= tables.pops(act);
                let rule = act;
                act = tables.nt_action(self.stack.at(self.stack.top), tables.lhs(act));
                self.stack.unstacked = act;
                self.reduce(rule);
                if act == ACCEPT_ACTION {
                    return true;
                }
                if act > NUM_RULES {
                    break;
                }
            }
        }
    }

    fn token_start(&self) -> i32 {
        self.scanner.start as i32
    }

    fn token_end(&self) -> i32 {
        self.scanner.end as i32 - 1
    }

    fn reset_modifiers(&mut self) {
        self.modifiers = 0;
        self.modifiers_start = -1;
        self.annotation_start = -1;
        self.comments.clear();
    }

    fn check_comment(&mut self) {
        let mut last = self.comments.len();
        if self.modifiers_start >= 0 && self.modifiers_start > self.annotation_start {
            while last > 0 && self.comments[last - 1].start as i32 > self.modifiers_start {
                last -= 1;
            }
        }
        if last > 0 {
            self.modifiers_start = self.comments[0].start as i32;
        }
    }

    fn flush_comments(&mut self, position: i32) -> i32 {
        let obsolete = |c: &Comment| c.end as i32 <= position;
        let mut kept = self.comments.len();
        while kept > 0 && !obsolete(&self.comments[kept - 1]) {
            kept -= 1;
        }
        let mut position = position;
        if let Some(next) = self.comments.get(kept).filter(|c| c.line) {
            let end = next.end as i32 - 1;
            if self.line(position) == self.line(end) {
                position = end;
                kept += 1;
            }
        }
        self.comments.drain(..kept);
        position
    }

    fn consume_token(&mut self) {
        let (start, end) = (self.token_start(), self.token_end());
        let token = self.token;
        match token {
            t::ARROW => {
                self.check_point = end + 1;
                self.elements[self.element].lambdas += 1;
            }
            t::SUPER | t::THIS => self.end_position = end,
            t::SWITCH => {
                self.nest();
                *self.nested.last_mut().expect("nested type") += 1;
            }
            t::NEW => self.reset_modifiers(),
            t::RBRACKET | t::PLUS_PLUS | t::MINUS_MINUS | t::LBRACE => {
                self.end_position = start;
                self.end_statement = end;
            }
            t::PLUS | t::MINUS | t::NOT | t::TWIDDLE => self.end_position = start,
            t::RBRACE | t::SEMICOLON => {
                self.end_statement = end;
                self.end_position = start - 1;
            }
            t::RPAREN => self.right_paren = end,
            t::LPAREN => self.left_paren = start,
            t::AT308 => self.type_annotation = true,
            t::EQUAL => {
                if let Kind::Annotation(a) = self.elements[self.element].kind
                    && self.annotations[a].equal_end == -1
                {
                    self.annotations[a].equal_end = end;
                }
            }
            _ if declared_modifier(token) != 0 => {
                self.modifiers |= declared_modifier(token);
                if self.modifiers_start < 0 {
                    self.modifiers_start = start;
                }
                self.add_modifier(self.modifiers_start);
            }
            _ => {}
        }
        self.values.push(Value {
            start,
            end,
            symbol: token,
            void: token == t::VOID,
            ..Value::default()
        });
    }

    fn add_modifier(&mut self, start: i32) {
        let element = &mut self.elements[self.element];
        if matches!(
            element.kind,
            Kind::Unit | Kind::Type(_) | Kind::Method(_) | Kind::Initializer(_) | Kind::Block(_)
        ) {
            element.modified = true;
            if element.modifiers_start < 0 {
                element.modifiers_start = start;
            }
        }
    }

    fn check_token(&mut self) {
        let (start, end) = (self.token_start(), self.token_end());
        match self.token {
            t::LBRACE => {
                let mut found = None;
                if !self.ignore_opening {
                    found = self.opening_brace(self.element, start - 1, end);
                }
                self.check_point = end + 1;
                if let Some(found) = found {
                    self.restart = true;
                    self.element = found;
                }
            }
            t::RBRACE if self.ignore_closing => self.ignore_closing = false,
            t::RBRACE => {
                self.brace_start = start - 1;
                self.brace_end = end;
                self.end_position = self.flush_comments(end);
                let found = self.closing_brace(self.element, start, end);
                self.check_point = end + 1;
                self.element = found;
            }
            token => {
                if token == t::SEMICOLON {
                    self.end_statement = end;
                    self.end_position = start - 1;
                    let enclosing = self.enclosing(self.element, |k| matches!(k, Kind::Type(_)));
                    if let Some(e) = enclosing {
                        self.elements[e].in_constants = false;
                    }
                }
                if self.brace_end > self.after_brace && self.scanner.end != self.scanner.start {
                    self.after_brace = start;
                }
            }
        }
        self.ignore_opening = false;
    }

    fn create(&mut self, kind: Kind, parent: Option<usize>, balance: i32) -> usize {
        let mut element = Element {
            kind,
            parent,
            balance,
            open: false,
            lambdas: 0,
            completed: false,
            pending: Vec::new(),
            modified: false,
            modifiers_start: -1,
            attached: None,
            members: Vec::new(),
            methods: Vec::new(),
            fields: Vec::new(),
            body: None,
            body_end: 0,
            in_constants: false,
            parameters: None,
            incomplete: false,
        };
        match kind {
            Kind::Type(id) => {
                element.open = self.types[id].constant_body || !self.type_at_header_end(id);
                element.in_constants = self.types[id].kind == TypeKind::Enum;
            }
            Kind::Method(id) => {
                element.open = self.methods[id].body_start != self.methods[id].end + 1;
            }
            Kind::Field(id) => element.completed = self.fields[id].initialized,
            Kind::Initializer(_) | Kind::Block(_) => element.open = true,
            _ => {}
        }
        if element.open && matches!(kind, Kind::Type(_) | Kind::Method(_)) {
            element.balance += 1;
        }
        self.elements.push(element);
        self.elements.len() - 1
    }

    fn type_at_header_end(&self, id: usize) -> bool {
        let ty = &self.types[id];
        let ends = ty.permits.or(ty.interfaces).or(ty.superclass);
        ty.body_start == ends.or(ty.parameters).unwrap_or(ty.end) + 1
    }

    fn enclosing(&self, from: usize, accept: impl Fn(Kind) -> bool) -> Option<usize> {
        let mut current = Some(from);
        while let Some(e) = current {
            if accept(self.elements[e].kind) {
                return Some(e);
            }
            current = self.elements[e].parent;
        }
        None
    }

    fn reset_pending(&mut self, e: usize) {
        if let Kind::Annotation(_) = self.elements[e].kind {
            if let Some(parent) = self.elements[e].parent {
                self.reset_pending(parent);
            }
            return;
        }
        let element = &mut self.elements[e];
        element.pending.clear();
        element.modified = false;
        element.modifiers_start = -1;
    }

    fn attach(&mut self, from: usize, to: usize, always: bool) {
        let source = &self.elements[from];
        if source.pending.is_empty() && !(always && source.modified) {
            return;
        }
        let first = source.pending.first().map(|&a| {
            let Kind::Annotation(id) = self.elements[a].kind else {
                return i32::MAX;
            };
            self.annotations[id].start
        });
        let modifiers = Some(source.modifiers_start).filter(|&s| source.modified && s >= 0);
        let start = first.into_iter().chain(modifiers).min();
        self.elements[to].attached = start;
    }

    fn open(&mut self, e: usize) {
        if !self.elements[e].open {
            self.elements[e].open = true;
            self.elements[e].balance += 1;
        }
    }

    fn update_end(&mut self, e: usize, brace_start: i32, end: i32) {
        match self.elements[e].kind {
            Kind::Type(id) => {
                if self.types[id].declared_end == 0 {
                    self.elements[e].body_end = 0;
                    self.types[id].declared_end = end;
                    self.types[id].body_end = end;
                }
            }
            Kind::Method(id) => {
                if self.methods[id].declared_end == 0 {
                    let (declared, body) = match self.after_brace >= end {
                        true => (self.brace_end, self.brace_start),
                        false => (end, brace_start - 1),
                    };
                    self.methods[id].declared_end = declared;
                    self.methods[id].body_end = body;
                }
            }
            Kind::Field(id) => {
                if self.fields[id].declared_end == 0 {
                    self.fields[id].declared_end = end;
                }
            }
            Kind::Initializer(id) => {
                let (closed_start, closed_end) = (self.brace_start, self.brace_end);
                let field = &mut self.fields[id];
                if field.declared_end != 0 {
                    return;
                }
                if self.after_brace >= end {
                    field.declared_end = closed_end.max(field.body_start);
                    field.body_end = closed_start.max(field.body_start);
                    return;
                }
                if end < field.declared_start {
                    field.declared_end = field.declared_start;
                    field.body_end = field.declared_end;
                } else {
                    field.declared_end = end;
                    field.body_end = brace_start - 1;
                }
                field.body_start = field.body_start.min(field.declared_end);
            }
            Kind::Block(id) | Kind::Local(id) if self.spans[id].end == 0 => {
                self.spans[id].end = end;
            }
            _ => {}
        }
    }

    fn update_end_at(&mut self, e: usize, end: i32) {
        self.update_end(e, end + 1, end);
    }

    fn leave(&mut self, e: usize, start: i32) -> Option<usize> {
        self.reset_pending(e);
        let parent = self.elements[e].parent?;
        let end = self.line_end_before(start - 1);
        self.update_end_at(e, end);
        Some(parent)
    }

    fn add_method(&mut self, e: usize, id: usize) -> usize {
        match self.elements[e].kind {
            Kind::Unit => {
                let Some(&last) = self.elements[e].members.last() else {
                    return e;
                };
                let Kind::Type(ty) = self.elements[last].kind else {
                    return e;
                };
                let start = std::mem::take(&mut self.elements[last].body_end);
                let end = std::mem::take(&mut self.types[ty].body_end);
                self.types[ty].declared_end = 0;
                let kind = self.types[ty].kind;
                if start > 0
                    && start < end
                    && !matches!(kind, TypeKind::Interface | TypeKind::Annotation)
                {
                    self.fields.push(Field {
                        kind: FieldKind::Initializer,
                        modifiers: 0,
                        void: false,
                        array: false,
                        initialized: false,
                        initialization_end: 0,
                        start: end,
                        end,
                        declared_start: end,
                        declared_end: end,
                        body_start: end,
                        body_end: end,
                    });
                    self.add_field(last, self.fields.len() - 1, 0);
                }
                self.reset_pending(e);
                self.add_method(last, id)
            }
            Kind::Type(ty) => {
                let end = self.types[ty].declared_end;
                if end != 0 && self.methods[id].declared_start > end {
                    self.elements[e].parameters = None;
                    self.reset_pending(e);
                    return match self.elements[e].parent {
                        Some(parent) => self.add_method(parent, id),
                        None => e,
                    };
                }
                let element = self.create(Kind::Method(id), Some(e), 0);
                self.elements[e].methods.push(element);
                if let Some((start, last)) = self.elements[e].parameters.take()
                    && self.methods[id].modifiers == 0
                    && self.line(self.methods[id].declared_start) == self.line(last)
                    && !(self.modifiers_start > last
                        && self.modifiers_start < self.methods[id].declared_start)
                {
                    self.methods[id].declared_start = start;
                }
                self.attach(e, element, true);
                self.reset_pending(e);
                self.elements[e].in_constants = false;
                self.open(e);
                match self.methods[id].declared_end {
                    0 => element,
                    _ => e,
                }
            }
            Kind::Block(_)
                if self.elements[e].parent.is_some_and(|p| {
                    self.elements[p].body == Some(e) && self.elements[p].parent.is_none()
                }) =>
            {
                self.reset_pending(e);
                e
            }
            _ => match self.leave(e, self.methods[id].declared_start) {
                Some(parent) => self.add_method(parent, id),
                None => e,
            },
        }
    }

    fn stays_inside(&self, id: usize) -> bool {
        let field = &self.fields[id];
        field.modifiers & !FINAL == 0 && field.kind == FieldKind::Field && !field.void
    }

    fn add_field(&mut self, e: usize, id: usize, balance: i32) -> usize {
        let start = self.fields[id].declared_start;
        match self.elements[e].kind {
            Kind::Unit => {
                let Some(&last) = self.elements[e].members.last() else {
                    return e;
                };
                if let Kind::Type(ty) = self.elements[last].kind {
                    self.elements[last].body_end = 0;
                    self.types[ty].declared_end = 0;
                    self.types[ty].body_end = 0;
                }
                self.reset_pending(e);
                self.add_field(last, id, balance)
            }
            Kind::Type(ty) => {
                self.elements[e].parameters = None;
                let end = self.types[ty].declared_end;
                if end != 0 && start > end {
                    self.reset_pending(e);
                    return match self.elements[e].parent {
                        Some(parent) => self.add_field(parent, id, balance),
                        None => e,
                    };
                }
                let kind = match self.fields[id].kind {
                    FieldKind::Initializer => Kind::Initializer(id),
                    _ => Kind::Field(id),
                };
                let element = self.create(kind, Some(e), balance);
                self.elements[e].fields.push(element);
                self.attach(e, element, false);
                self.reset_pending(e);
                self.open(e);
                match self.fields[id].declared_end {
                    0 => element,
                    _ => e,
                }
            }
            Kind::Method(m) => {
                if !self.elements[e].open
                    && self.methods[m].declared_end == 0
                    && self.elements[e].incomplete
                {
                    if !self.elements[e].pending.is_empty() {
                        self.methods[m].body_start = self.fields[id].end + 1;
                    }
                    self.reset_pending(e);
                    return e;
                }
                self.reset_pending(e);
                let Some(parent) = self.elements[e].parent else {
                    return e;
                };
                if !self.stays_inside(id) {
                    let end = self.line_end_before(start - 1);
                    self.update_end_at(e, end);
                    return self.add_field(parent, id, balance);
                }
                let end = self.methods[m].declared_end;
                if end > 0 && start > end {
                    return self.add_field(parent, id, balance);
                }
                self.open(e);
                e
            }
            Kind::Initializer(f) => {
                self.reset_pending(e);
                let Some(parent) = self.elements[e].parent else {
                    return e;
                };
                if !self.stays_inside(id) {
                    let end = self.line_end_before(start - 1);
                    self.update_end_at(e, end);
                    return self.add_field(parent, id, balance);
                }
                let end = self.fields[f].declared_end;
                if end > 0 && start > end {
                    return self.add_field(parent, id, balance);
                }
                e
            }
            Kind::Field(f) => {
                let Some(parent) = self.elements[e].parent else {
                    return e;
                };
                let field = &self.fields[f];
                let end = match field.declared_start == start {
                    true if field.initialized => field.initialization_end,
                    true => field.end,
                    false => self.line_end_before(start - 1),
                };
                self.update_end_at(e, end);
                self.add_field(parent, id, balance)
            }
            Kind::Block(b) => {
                self.reset_pending(e);
                let Some(parent) = self.elements[e].parent else {
                    return e;
                };
                if !self.stays_inside(id) {
                    let end = self.line_end_before(start - 1);
                    self.update_end_at(e, end);
                    return self.add_field(parent, id, balance);
                }
                let end = self.spans[b].end;
                if end != 0 && start > end {
                    return self.add_field(parent, id, balance);
                }
                e
            }
            _ => match self.leave(e, start) {
                Some(parent) => self.add_field(parent, id, balance),
                None => e,
            },
        }
    }

    fn member_type(&mut self, e: usize, id: usize) -> usize {
        let element = self.create(Kind::Type(id), Some(e), 0);
        self.elements[e].members.push(element);
        self.attach(e, element, false);
        self.reset_pending(e);
        element
    }

    fn add_type(&mut self, e: usize, id: usize) -> usize {
        let ty = self.types[id].clone();
        let start = ty.declared_start;
        let kept = |e: usize, element: usize| match ty.declared_end {
            0 => element,
            _ => e,
        };
        match self.elements[e].kind {
            Kind::Unit => {
                if ty.anonymous
                    && let Some(&last) = self.elements[e].members.last()
                    && let Kind::Type(owner) = self.elements[last].kind
                {
                    self.elements[last].body_end = 0;
                    self.types[owner].body_end = 0;
                    self.types[owner].declared_end = 0;
                    self.elements[last].balance += 1;
                    self.reset_pending(e);
                    return self.add_type(last, id);
                }
                let element = self.member_type(e, id);
                kept(e, element)
            }
            Kind::Type(owner) => {
                self.elements[e].parameters = None;
                let end = self.types[owner].declared_end;
                if end != 0 && start > end {
                    self.reset_pending(e);
                    return match self.elements[e].parent {
                        Some(parent) => self.add_type(parent, id),
                        None => e,
                    };
                }
                self.elements[e].in_constants = false;
                if ty.anonymous {
                    let Some(&last) = self.elements[e].methods.last() else {
                        return e;
                    };
                    if let Kind::Method(m) = self.elements[last].kind {
                        self.methods[m].body_end = 0;
                        self.methods[m].declared_end = 0;
                    }
                    self.elements[last].balance += 1;
                    self.reset_pending(e);
                    return self.add_type(last, id);
                }
                let element = self.member_type(e, id);
                self.open(e);
                kept(e, element)
            }
            Kind::Method(m) => {
                let end = self.methods[m].declared_end;
                if end != 0 && start > end {
                    return match self.elements[e].parent {
                        Some(parent) => self.add_type(parent, id),
                        None => e,
                    };
                }
                if ty.local {
                    let body = match self.elements[e].body {
                        Some(body) => body,
                        None => {
                            let start = self.methods[m].body_start;
                            self.add_block(e, Span { start, end: 0 }, 1)
                        }
                    };
                    self.reset_pending(e);
                    return self.add_block_type(body, id, true);
                }
                if matches!(ty.kind, TypeKind::Interface | TypeKind::Annotation) {
                    self.reset_pending(e);
                    let end = self.line_end_before(start - 1);
                    self.update_end_at(e, end);
                    return match self.elements[e].parent {
                        Some(parent) => self.add_type(parent, id),
                        None => e,
                    };
                }
                let element = self.member_type(e, id);
                self.open(e);
                element
            }
            Kind::Initializer(f) => {
                let end = self.fields[f].declared_end;
                if end != 0 && start > end {
                    self.reset_pending(e);
                    return match self.elements[e].parent {
                        Some(parent) => self.add_type(parent, id),
                        None => e,
                    };
                }
                if ty.local {
                    let start = self.fields[f].start;
                    let block = self.add_block(e, Span { start, end: 0 }, 1);
                    self.reset_pending(e);
                    return self.add_type(block, id);
                }
                let element = self.member_type(e, id);
                self.open(e);
                element
            }
            Kind::Field(f)
                if !self.elements[e].completed
                    && ty.anonymous
                    && (self.fields[f].declared_end == 0
                        || ty.start <= self.fields[f].declared_end) =>
            {
                let element = self.create(Kind::Type(id), Some(e), 0);
                self.elements[e].members.push(element);
                element
            }
            Kind::Block(_) => self.add_block_type(e, id, false),
            Kind::Annotation(a) if !self.annotations[a].done && ty.anonymous => e,
            _ => match self.leave(e, start) {
                Some(parent) => self.add_type(parent, id),
                None => e,
            },
        }
    }

    fn add_block_type(&mut self, e: usize, id: usize, delegated: bool) -> usize {
        let Kind::Block(b) = self.elements[e].kind else {
            return e;
        };
        let end = self.spans[b].end;
        if end != 0 && self.types[id].declared_start > end {
            self.reset_pending(e);
            return match self.elements[e].parent.filter(|_| !delegated) {
                Some(parent) => self.add_type(parent, id),
                None => e,
            };
        }
        let element = self.member_type(e, id);
        match self.types[id].declared_end {
            0 => element,
            _ => e,
        }
    }

    fn add_block(&mut self, e: usize, span: Span, balance: i32) -> usize {
        let new = |this: &mut Recovery| {
            this.spans.push(span);
            let kind = Kind::Block(this.spans.len() - 1);
            this.create(kind, Some(e), balance)
        };
        let outside = |end: i32| end > 0 && span.start > end;
        let up = |this: &mut Recovery| {
            this.reset_pending(e);
            match this.elements[e].parent {
                Some(parent) => this.add_block(parent, span, balance),
                None => e,
            }
        };
        match self.elements[e].kind {
            Kind::Method(m) => {
                if outside(self.methods[m].declared_end) {
                    return up(self);
                }
                self.open(e);
                let block = new(self);
                let body = *self.elements[e].body.get_or_insert(block);
                if span.end == 0 { body } else { e }
            }
            Kind::Initializer(f) => {
                if outside(self.fields[f].declared_end) {
                    return up(self);
                }
                self.open(e);
                let Some(body) = self.elements[e].body else {
                    let block = new(self);
                    self.elements[e].body = Some(block);
                    return block;
                };
                if let Kind::Block(b) = self.elements[body].kind {
                    self.spans[b].end = 0;
                }
                match span.end {
                    0 => body,
                    _ => self.add_block(body, span, balance),
                }
            }
            Kind::Block(b) => {
                self.reset_pending(e);
                if outside(self.spans[b].end) {
                    return up(self);
                }
                let block = new(self);
                self.elements[e].members.push(block);
                if span.end == 0 { block } else { e }
            }
            Kind::Type(_) => {
                self.elements[e].parameters = None;
                self.reset_pending(e);
                self.fields.push(Field {
                    kind: FieldKind::Initializer,
                    modifiers: 0,
                    void: false,
                    array: false,
                    initialized: false,
                    initialization_end: 0,
                    start: span.start,
                    end: 0,
                    declared_start: span.start,
                    declared_end: 0,
                    body_start: 0,
                    body_end: 0,
                });
                self.add_field(e, self.fields.len() - 1, balance)
            }
            _ => match self.leave(e, span.start) {
                Some(parent) => self.add_block(parent, span, balance),
                None => e,
            },
        }
    }

    fn add_local(&mut self, e: usize, span: Span, declared: i32) -> usize {
        match self.elements[e].kind {
            Kind::Field(_) if self.elements[e].lambdas > 0 => e,
            Kind::Method(m) => {
                self.reset_pending(e);
                let end = self.methods[m].declared_end;
                if end != 0 && declared > end {
                    return match self.elements[e].parent {
                        Some(parent) => self.add_local(parent, span, declared),
                        None => e,
                    };
                }
                if let Some(body) = self.elements[e].body {
                    return self.add_local(body, span, declared);
                }
                let start = self.methods[m].body_start;
                let mut block = self.add_block(e, Span { start, end: 0 }, 1);
                if self.elements[e].balance > 0 {
                    for _ in 1..self.elements[e].balance {
                        block = self.add_block(block, Span { start: 0, end: 0 }, 1);
                    }
                    self.elements[e].balance = 1;
                }
                self.add_local(block, span, declared)
            }
            Kind::Initializer(f) => {
                let end = self.fields[f].declared_end;
                if end != 0 && declared > end {
                    self.reset_pending(e);
                    return match self.elements[e].parent {
                        Some(parent) => self.add_local(parent, span, declared),
                        None => e,
                    };
                }
                if let Some(body) = self.elements[e].body {
                    self.reset_pending(e);
                    return self.add_local(body, span, declared);
                }
                let start = self.fields[f].start;
                let mut block = self.add_block(e, Span { start, end: 0 }, 1);
                if self.elements[e].balance > 0 {
                    for _ in 1..self.elements[e].balance {
                        block = self.add_block(block, Span { start: 0, end: 0 }, 1);
                    }
                    self.elements[e].balance = 1;
                }
                self.add_local(block, span, declared)
            }
            Kind::Block(b) => {
                self.reset_pending(e);
                let end = self.spans[b].end;
                if end != 0 && declared > end {
                    return match self.elements[e].parent {
                        Some(parent) => self.add_local(parent, span, declared),
                        None => e,
                    };
                }
                self.spans.push(span);
                let kind = Kind::Local(self.spans.len() - 1);
                let element = self.create(kind, Some(e), 0);
                self.elements[e].members.push(element);
                if span.end == 0 { element } else { e }
            }
            Kind::Unit | Kind::Module => e,
            _ => match self.leave(e, declared) {
                Some(parent) => self.add_local(parent, span, declared),
                None => e,
            },
        }
    }

    fn add_import(&mut self, e: usize, start: i32) -> usize {
        match self.elements[e].kind {
            Kind::Unit => {
                self.reset_pending(e);
                e
            }
            _ => match self.leave(e, start) {
                Some(parent) => self.add_import(parent, start),
                None => e,
            },
        }
    }

    fn add_annotation(&mut self, e: usize, start: i32, name_end: i32) -> usize {
        match self.elements[e].kind {
            Kind::Unit
            | Kind::Type(_)
            | Kind::Method(_)
            | Kind::Initializer(_)
            | Kind::Block(_)
            | Kind::Annotation(_) => {
                if let Kind::Method(_) = self.elements[e].kind
                    && let Some(&last) = self.elements[e].pending.last()
                    && let Kind::Annotation(a) = self.elements[last].kind
                    && self.annotations[a].start == start
                {
                    return e;
                }
                self.annotations.push(Pending {
                    start,
                    done: false,
                    name_end,
                    kind: AnnotationKind::Marker,
                    value_end: -1,
                    named: false,
                    equal_end: -1,
                });
                let kind = Kind::Annotation(self.annotations.len() - 1);
                let element = self.create(kind, Some(e), 0);
                if !matches!(self.elements[e].kind, Kind::Annotation(_)) {
                    self.elements[e].pending.push(element);
                }
                element
            }
            _ => match self.leave(e, start) {
                Some(parent) => self.add_annotation(parent, start, name_end),
                None => e,
            },
        }
    }

    fn opening_brace(&mut self, e: usize, start: i32, end: i32) -> Option<usize> {
        match self.elements[e].kind {
            Kind::Type(ty) => {
                if self.elements[e].balance == 0 {
                    let header = matches!(
                        self.last_ignored,
                        INVALID
                            | t::EXTENDS
                            | t::IMPLEMENTS
                            | t::RESTRICTED_PERMITS
                            | t::GREATER
                            | t::RIGHT_SHIFT
                            | t::UNSIGNED_RIGHT_SHIFT
                    );
                    if !header || self.static_start != 0 {
                        self.elements[e].open = true;
                        self.elements[e].balance = 1;
                    }
                }
                if self.elements[e].balance == 1
                    && (self.static_start != 0 || self.types[ty].kind != TypeKind::Record)
                {
                    self.fields.push(Field {
                        kind: FieldKind::Initializer,
                        modifiers: 0,
                        void: false,
                        array: false,
                        initialized: false,
                        initialization_end: 0,
                        start: self.token_start(),
                        end: 0,
                        declared_start: match self.static_start {
                            0 => self.token_start(),
                            start => start,
                        },
                        declared_end: 0,
                        body_start: self.scanner.end as i32,
                        body_end: 0,
                    });
                    return Some(self.add_field(e, self.fields.len() - 1, 1));
                }
                self.opening_default(e, end)
            }
            Kind::Method(_) => {
                if self.elements[e].balance == 0
                    && !matches!(self.last_ignored, INVALID | t::THROWS)
                {
                    self.elements[e].open = true;
                    self.elements[e].balance = 1;
                }
                self.opening_default(e, end)
            }
            Kind::Field(f) => {
                let field = &self.fields[f];
                if field.declared_end == 0 && (!field.array || !self.elements[e].completed) {
                    self.elements[e].balance += 1;
                    return None;
                }
                self.update_end(e, start - 1, end - 1);
                let parent = self.elements[e].parent?;
                self.opening_brace(parent, start, end)
            }
            Kind::Initializer(_) => {
                self.elements[e].balance += 1;
                Some(e)
            }
            Kind::Block(_) => {
                let span = Span {
                    start: self.token_start(),
                    end: 0,
                };
                Some(self.add_block(e, span, 1))
            }
            Kind::Local(_) => {
                self.update_end(e, start - 1, end - 1);
                let parent = self.elements[e].parent?;
                self.opening_brace(parent, start, end)
            }
            _ => self.opening_default(e, end),
        }
    }

    fn opening_default(&mut self, e: usize, end: i32) -> Option<usize> {
        self.elements[e].balance += 1;
        if self.elements[e].balance != 1 {
            return None;
        }
        self.elements[e].open = true;
        match self.elements[e].kind {
            Kind::Type(id) => self.types[id].body_start = end + 1,
            Kind::Method(id) => self.methods[id].body_start = end + 1,
            _ => {}
        }
        Some(e)
    }

    fn closing_default(&mut self, e: usize, start: i32, end: i32) -> usize {
        self.elements[e].balance -= 1;
        match self.elements[e].parent {
            Some(parent) if self.elements[e].balance <= 0 => {
                self.update_end(e, start, end);
                parent
            }
            _ => e,
        }
    }

    fn closing_brace(&mut self, e: usize, start: i32, end: i32) -> usize {
        let parent = self.elements[e].parent;
        match self.elements[e].kind {
            Kind::Type(_) => {
                let found = self.closing_default(e, start, end);
                if found != e {
                    self.elements[e].body_end = start - 1;
                }
                found
            }
            Kind::Method(id) => {
                if self.methods[id].annotation {
                    self.update_end(e, start, end);
                    return match parent {
                        Some(parent) if !self.elements[e].open => {
                            self.closing_brace(parent, start, end)
                        }
                        _ => e,
                    };
                }
                if let Some(parent) = parent
                    && !self.elements[e].open
                    && let Kind::Type(ty) = self.elements[parent].kind
                    && self.types[ty].kind == TypeKind::Interface
                {
                    self.update_end(e, start - 1, start - 1);
                    return self.closing_brace(parent, start, end);
                }
                self.closing_default(e, start, end)
            }
            Kind::Field(id) => {
                if self.elements[e].balance > 0 {
                    self.elements[e].balance -= 1;
                    if self.elements[e].balance == 0 {
                        if self.fields[id].kind == FieldKind::Constant {
                            self.update_end_at(e, end);
                            return parent.unwrap_or(e);
                        }
                        if self.fields[id].declared_end > 0 {
                            self.elements[e].completed = true;
                        }
                    }
                    return e;
                }
                if self.elements[e].balance == 0 {
                    self.elements[e].completed = true;
                    self.update_end_at(e, end - 1);
                }
                match parent {
                    Some(parent) => self.closing_brace(parent, start, end),
                    None => e,
                }
            }
            Kind::Block(_) => {
                self.elements[e].balance -= 1;
                let Some(parent) = parent.filter(|_| self.elements[e].balance <= 0) else {
                    return e;
                };
                self.update_end(e, start, end);
                let owner = |k: Kind| matches!(k, Kind::Method(_));
                let method = self.enclosing(e, owner);
                let initializer = self.enclosing(e, |k| matches!(k, Kind::Initializer(_)));
                let owns = |o: Option<usize>| o.is_some_and(|o| self.elements[o].body == Some(e));
                if owns(method) || owns(initializer) {
                    return self.closing_brace(parent, start, end);
                }
                parent
            }
            Kind::Local(_) | Kind::Annotation(_) => {
                if self.elements[e].balance > 0 {
                    self.elements[e].balance -= 1;
                    return e;
                }
                match parent {
                    Some(parent) => self.closing_brace(parent, start, end),
                    None => e,
                }
            }
            _ => self.closing_default(e, start, end),
        }
    }

    fn update_from_parser(&mut self, e: usize) {
        match self.elements[e].kind {
            Kind::Type(id) => self.update_type(id),
            Kind::Method(id) => self.update_method(e, id),
            Kind::Annotation(id) => self.update_annotation(e, id),
            _ => {}
        }
    }

    fn update_type(&mut self, id: usize) {
        if !self.type_at_header_end(id) || self.types[id].anonymous {
            return;
        }
        if !self.items.is_empty() {
            let Some(owner) = self.header_type else {
                return;
            };
            let record = self.types[owner].kind == TypeKind::Record && self.components;
            let inside = self.right_paren < self.left_paren;
            for item in &self.items {
                match item.kind {
                    ItemKind::Component if record => {
                        if inside {
                            self.right_paren = item.end + 1;
                        }
                    }
                    ItemKind::Listed => {}
                    _ => return,
                }
            }
            match record {
                true => self.close_components(owner),
                false => {
                    let end = self.items.last().map_or(0, |i| i.end);
                    self.list_types(owner, end);
                }
            }
        } else if let Some(&(name_end, end)) = self.parameters.last()
            && let Some(owner) = self.header_type
        {
            self.types[owner].parameters = Some(name_end);
            self.types[owner].body_start = end + 1;
            self.parameters.clear();
            self.check_point = end + 1;
        }
    }

    fn list_types(&mut self, id: usize, end: i32) {
        self.types[id].interfaces = Some(end);
        self.types[id].body_start = end + 1;
        self.items.clear();
        self.check_point = end + 1;
    }

    fn close_components(&mut self, id: usize) {
        self.components = false;
        self.types[id].body_start = self.right_paren + 1;
        self.items.clear();
        self.check_point = self.right_paren + 1;
        if self.elements[self.element].kind != Kind::Type(id) {
            self.reset_modifiers();
        }
    }

    fn update_method(&mut self, e: usize, id: usize) {
        let method = &self.methods[id];
        if method.body_start != method.end + 1
            || self.elements[e].parent.is_none()
            || self.items.is_empty()
        {
            return;
        }
        if method.end == self.right_paren {
            let listed = self.items.iter().all(|i| i.kind == ItemKind::Listed);
            if listed && self.header_method.is_some() {
                let end = self.items.last().map_or(0, |i| i.end);
                self.throws(id, end);
            } else {
                self.items.clear();
            }
            return;
        }
        if self.token == t::LPAREN || self.token == t::SEMICOLON {
            self.items.pop();
            self.token = t::NONE;
        }
        let inside = self.right_paren < self.left_paren;
        for count in 0..self.items.len() {
            let item = self.items[count];
            if item.kind != ItemKind::Parameter || item.modifiers & !FINAL != 0 || item.void {
                self.items.truncate(count);
                self.token = t::NONE;
                break;
            }
            if inside {
                self.right_paren = item.end + 1;
            }
        }
        if let Some(last) = self.items.last().copied()
            && let Some(owner) = self.header_method
        {
            self.close_parameters(owner);
            if self.element == e {
                self.methods[id].end = last.end;
                self.methods[id].body_start = last.end + 1;
                self.check_point = last.end + 1;
            }
        }
    }

    fn close_parameters(&mut self, id: usize) {
        let length = self.items.len();
        let right = self.right_paren;
        self.methods[id].end = right;
        self.methods[id].body_start = right + 1;
        self.methods[id].parameters = self.items.drain(..).map(|i| (i.start, i.end)).collect();
        self.check_point = right + 1;
        if self.elements[self.element].kind == Kind::Method(id) {
            return;
        }
        if self.methods[id].constructor
            && (length != 0 || self.token == t::LBRACE || self.token == t::THROWS)
        {
            self.element = self.add_method(self.element, id);
            self.last_ignored = INVALID;
        }
    }

    fn throws(&mut self, id: usize, end: i32) {
        self.methods[id].end = end;
        self.methods[id].body_start = end + 1;
        self.items.clear();
        self.check_point = end + 1;
    }

    fn update_annotation(&mut self, e: usize, id: usize) {
        if self.annotations[id].done {
            return;
        }
        let pending = &self.annotations[id];
        let named = match pending.named {
            true if pending.equal_end > -1 => Some(pending.equal_end),
            true => Some(self.values.last().map_or(pending.name_end, |v| v.end)),
            false => None,
        };
        let end = match pending.kind {
            AnnotationKind::Normal | AnnotationKind::Single if pending.value_end >= 0 => {
                named.unwrap_or(pending.value_end)
            }
            _ => named.unwrap_or(pending.name_end),
        };
        self.annotations[id].done = true;
        if let Some(parent) = self.elements[e].parent {
            self.element = parent;
        }
        if self.check_point < end {
            self.check_point = end + 1;
        }
        if let Some(parent) = self.elements[e].parent {
            self.update_from_parser(parent);
        }
    }

    fn nest(&mut self) {
        self.nested.push(0);
        self.variables.push(Vec::new());
    }

    fn unnest(&mut self) {
        if self.nested.len() > 1 {
            self.nested.pop();
            self.variables.pop();
        }
    }

    fn enter(&mut self, delta: i32) {
        if let Some(depth) = self.nested.last_mut() {
            *depth += delta;
        }
    }

    fn reduce(&mut self, rule: i32) {
        let count = (self.tables.pops(rule) + 1) as usize;
        let from = self.values.len().saturating_sub(count);
        let parts: Vec<Value> = self.values.drain(from..).collect();
        let shown: Vec<&Value> = parts.iter().filter(|v| !v.empty).collect();
        let name = self.tables.rule(rule);
        let mut value = Value {
            start: self.token_start(),
            end: self.token_start() - 1,
            empty: true,
            symbol: -rule,
            ..Value::default()
        };
        if let (Some(first), Some(last)) = (shown.first(), shown.last()) {
            value.start = first.start;
            value.end = last.end;
            value.empty = false;
            value.declared = parts[0].declared;
            if matches!(name, "PrimitiveType" | "Type" | "ReferenceType") {
                value.void = last.void;
                value.array = last.array;
            }
            if matches!(
                name,
                "GenericType" | "ReferenceType1" | "VariableDeclaratorId"
            ) {
                value.end = first.end;
            }
        }
        value.array |= name == "ArrayType" || name == "VariableDeclaratorId" && shown.len() > 1;
        self.act(action(rule), &parts, &mut value);
        self.values.push(value);
    }

    fn new_type(&mut self, kind: TypeKind, name: Value, start: i32, modifiers: Value) -> usize {
        let start = match modifiers.start >= 0 {
            true => modifiers.start,
            false => start,
        };
        self.types.push(Type {
            kind,
            anonymous: false,
            local: self.nested.last().is_some_and(|&n| n != 0) && kind != TypeKind::Enum,
            constant_body: false,
            start: name.start,
            end: name.end,
            declared_start: start,
            declared_end: 0,
            body_start: name.end + 1,
            body_end: 0,
            parameters: None,
            superclass: None,
            interfaces: None,
            permits: None,
        });
        let id = self.types.len() - 1;
        self.items.clear();
        self.header_type = Some(id);
        self.check_point = name.end + 1;
        self.element = self.add_type(self.element, id);
        self.last_ignored = INVALID;
        id
    }

    fn new_method(&mut self, method: Method, type_start: Option<i32>, generic: bool) {
        self.methods.push(method);
        let id = self.methods.len() - 1;
        self.items.clear();
        self.header_method = Some(id);
        let (start, body) = (self.methods[id].start, self.methods[id].body_start);
        let in_type = matches!(self.elements[self.element].kind, Kind::Type(_));
        let accepted = match type_start {
            Some(at) => in_type || self.line(at) == self.line(start),
            None => {
                self.check_point = body;
                in_type && self.last_ignored != t::DOT || self.methods[id].modifiers != 0
            }
        };
        if accepted {
            if in_type && generic && type_start.is_some() {
                self.elements[self.element].parameters = None;
            }
            self.check_point = body;
            self.element = self.add_method(self.element, id);
            self.last_ignored = INVALID;
        } else if type_start.is_some() {
            self.check_point = start;
            self.restart = true;
        }
    }

    fn in_annotation_type(&self) -> bool {
        let owner = self.enclosing(self.element, |k| matches!(k, Kind::Type(_)));
        owner.is_some_and(|e| {
            matches!(self.elements[e].kind, Kind::Type(id)
                if self.types[id].kind == TypeKind::Annotation)
        })
    }

    fn method_name(&mut self, parts: &[Value], annotation: bool, generic: bool) {
        let count = parts.len();
        if count < 4 {
            return;
        }
        let (name, ty, modifiers) = (parts[count - 2], parts[count - 3], parts[0]);
        let method = Method {
            constructor: false,
            untyped: false,
            annotation,
            semicolon: false,
            modifiers: modifiers.modifiers,
            in_interface: false,
            parameters: Vec::new(),
            start: name.start,
            name_end: name.end,
            end: self.left_paren,
            declared_start: modifiers.start,
            declared_end: 0,
            body_start: self.left_paren + 1,
            body_end: 0,
        };
        self.new_method(method, Some(ty.start), generic);
    }

    fn constructor_name(&mut self, parts: &[Value], compact: bool, generic: bool) {
        if self.last_ignored == t::NEW {
            self.check_point = self.token_start();
            self.restart = true;
            return;
        }
        let name = match compact {
            true => parts[parts.len() - 1],
            false => parts[parts.len() - 2],
        };
        let end = match compact {
            true => name.end,
            false => self.left_paren,
        };
        let method = Method {
            constructor: true,
            untyped: false,
            annotation: false,
            semicolon: false,
            modifiers: parts[0].modifiers | if compact { DEFAULT } else { 0 },
            in_interface: false,
            parameters: Vec::new(),
            start: name.start,
            name_end: name.end,
            end,
            declared_start: parts[0].start,
            declared_end: 0,
            body_start: end + 1,
            body_end: 0,
        };
        self.new_method(method, None, generic);
    }

    fn type_header_name(&mut self, id: usize) {
        if let Some(&(name_end, end)) = self.parameters.last() {
            self.types[id].parameters = Some(name_end);
            self.types[id].body_start = end + 1;
        }
        self.parameters.clear();
        self.check_point = self.types[id].body_start;
        if let Kind::Type(_) = self.elements[self.element].kind {
            self.elements[self.element].parameters = None;
        } else {
            self.element = self.add_type(self.element, id);
            self.last_ignored = INVALID;
        }
    }

    fn anonymous(&mut self, start: i32, end: i32, body: i32, constant: bool) -> usize {
        self.types.push(Type {
            kind: TypeKind::Class,
            anonymous: true,
            local: true,
            constant_body: constant,
            start,
            end,
            declared_start: start,
            declared_end: 0,
            body_start: body,
            body_end: 0,
            parameters: None,
            superclass: None,
            interfaces: None,
            permits: None,
        });
        self.types.len() - 1
    }

    fn header_done(&mut self, method: Option<usize>) {
        let next = self.scanner.end as i32;
        if let Some(id) = method {
            match self.token {
                t::LBRACE => {
                    self.methods[id].body_start = next;
                    if !self.methods[id].constructor
                        && let Kind::Method(own) = self.elements[self.element].kind
                        && own != id
                    {
                        self.ignore_opening = true;
                        self.elements[self.element].balance += 1;
                    }
                }
                t::SEMICOLON => {
                    self.methods[id].semicolon = true;
                    self.methods[id].declared_end = next - 1;
                    self.methods[id].body_end = next - 1;
                    if self.elements[self.element].kind == Kind::Method(id)
                        && let Some(parent) = self.elements[self.element].parent
                    {
                        self.element = parent;
                    }
                }
                _ => {}
            }
        } else if let Some(id) = self.header_type
            && self.token == t::LBRACE
        {
            self.types[id].body_start = next;
            self.comments.clear();
        }
        self.restart = true;
    }

    fn enter_variable(&mut self) {
        let Some(&name) = self.values.last() else {
            return;
        };
        let local = self.nested.last().is_some_and(|&n| n != 0);
        let mut at = self.values.len() - 1;
        let further = at > 0 && self.values[at - 1].symbol == t::COMMA;
        if further {
            at = at.saturating_sub(2);
        }
        if local {
            let ty = self.values[at.saturating_sub(2)];
            let start = match self.values.get(at.wrapping_sub(3)) {
                Some(before) if before.modifiers != 0 => before.start,
                _ => ty.start,
            };
            if let Some(all) = self.variables.last_mut() {
                all.push(Variable::Local);
            }
            if !matches!(self.elements[self.element].kind, Kind::Type(_))
                && (self.token == t::DOT || self.line(ty.start) != self.line(name.start))
            {
                self.check_point = name.start;
                self.restart = true;
                return;
            }
            self.check_point = name.end + 1;
            let span = Span {
                start: name.start,
                end: 0,
            };
            self.element = self.add_local(self.element, span, start);
            self.last_ignored = INVALID;
            return;
        }
        let ty = self.values[at.saturating_sub(1)];
        let modifiers = self.values[at.saturating_sub(2)];
        self.fields.push(Field {
            kind: FieldKind::Field,
            modifiers: modifiers.modifiers,
            void: ty.void && !name.array,
            array: ty.array || name.array,
            initialized: false,
            initialization_end: 0,
            start: name.start,
            end: name.end,
            declared_start: modifiers.start,
            declared_end: 0,
            body_start: 0,
            body_end: 0,
        });
        let id = self.fields.len() - 1;
        if let Some(all) = self.variables.last_mut() {
            all.push(Variable::Field(id));
        }
        if !matches!(self.elements[self.element].kind, Kind::Type(_))
            && (self.token == t::DOT || self.line(ty.start) != self.line(name.start))
        {
            self.check_point = name.start;
            self.restart = true;
            return;
        }
        self.check_point = name.end + 1;
        self.element = self.add_field(self.element, id, 0);
        self.last_ignored = INVALID;
    }

    fn exit_variable(&mut self) {
        let Some(parent) = self.elements[self.element].parent else {
            return;
        };
        match self.elements[self.element].kind {
            Kind::Local(id) => {
                let start = self.spans[id].start;
                self.update_end_at(self.element, start);
                self.element = parent;
            }
            Kind::Field(id) if self.elements[self.element].balance <= 0 => {
                let end = self.fields[id].end;
                self.update_end_at(self.element, end);
                self.element = parent;
            }
            _ => {}
        }
    }

    fn act(&mut self, action: Action, parts: &[Value], value: &mut Value) {
        let last = parts.last().copied().unwrap_or_default();
        match action {
            Action::Nothing => {}
            Action::DefaultModifiers | Action::ModifiersDone => {
                let saved = self.modifiers_start;
                self.check_comment();
                if action == Action::ModifiersDone && self.modifiers_start >= saved {
                    self.modifiers_start = saved;
                }
                value.modifiers = self.modifiers;
                value.start = match self.modifiers_start {
                    -1 if action == Action::DefaultModifiers => self.token_start(),
                    start => start,
                };
                self.reset_modifiers();
            }
            Action::PushModifiers | Action::PushRealModifiers => {
                if action == Action::PushRealModifiers {
                    self.check_comment();
                }
                value.modifiers = self.modifiers;
                value.start = self.modifiers_start;
                self.reset_modifiers();
            }
            Action::CombineModifiers => {
                value.modifiers = parts[0].modifiers | last.modifiers | DEFAULT;
                value.start = parts[0].start;
                value.empty = false;
                self.add_modifier(parts[0].start);
            }
            Action::AnnotationAsModifier => {
                if self.modifiers_start < 0 {
                    self.modifiers_start = last.start;
                    self.annotation_start = last.start;
                }
            }
            Action::PackageComment => {
                self.check_comment();
                self.reset_modifiers();
            }
            Action::AnnotationName => {
                if !self.type_annotation {
                    if self.check_point < last.end {
                        self.check_point = last.end + 1;
                    }
                    self.element = self.add_annotation(self.element, parts[0].start, last.end);
                }
                self.type_annotation = false;
            }
            Action::MarkerAnnotation | Action::ClosedAnnotation => {
                if action == Action::ClosedAnnotation && self.check_point < last.end {
                    self.check_point = last.end + 1;
                }
                if let Kind::Annotation(id) = self.elements[self.element].kind {
                    self.annotations[id].done = true;
                    if let Some(parent) = self.elements[self.element].parent {
                        self.element = parent;
                    }
                }
            }
            Action::MemberValuePair | Action::SingleMemberValue => {
                if let Kind::Annotation(id) = self.elements[self.element].kind {
                    self.annotations[id].kind = match action {
                        Action::MemberValuePair => AnnotationKind::Normal,
                        _ => AnnotationKind::Single,
                    };
                    self.annotations[id].value_end = value.end;
                }
            }
            Action::EnterMemberValue => {
                if let Kind::Annotation(id) = self.elements[self.element].kind {
                    self.annotations[id].named = true;
                }
            }
            Action::ExitMemberValue => {
                if let Kind::Annotation(id) = self.elements[self.element].kind {
                    self.annotations[id].named = false;
                    self.annotations[id].equal_end = -1;
                }
            }
            Action::EnterValueArray => {
                self.ignore_opening = true;
                self.elements[self.element].balance += 1;
            }
            Action::DimWithOrWithoutExpr => {
                if self.token == t::LBRACE && parts.len() < 4 {
                    self.ignore_opening = true;
                    self.elements[self.element].balance += 1;
                }
            }
            Action::ZeroTypeAnnotations => {
                if let Kind::Annotation(id) = self.elements[self.element].kind {
                    if let Some(parent) = self.elements[self.element].parent
                        && matches!(self.elements[parent].kind, Kind::Method(_))
                        && !self.elements[parent].open
                        && self.token == t::RPAREN
                    {
                        self.elements[parent].incomplete = true;
                    }
                    if self.values.last().is_some_and(|v| v.symbol == t::LPAREN)
                        && !parts.is_empty()
                    {
                        self.annotations[id].named = true;
                    }
                }
            }
            Action::ClassName | Action::RecordName1 | Action::InterfaceName | Action::EnumName => {
                let kind = match action {
                    Action::ClassName => TypeKind::Class,
                    Action::RecordName1 => TypeKind::Record,
                    Action::InterfaceName => TypeKind::Interface,
                    _ => TypeKind::Enum,
                };
                let id = self.new_type(kind, last, parts[1].start, parts[0]);
                value.declared = Some(id);
            }
            Action::EnumNameGeneric => {
                self.parameters.clear();
                self.new_type(TypeKind::Enum, parts[2], parts[1].start, parts[0]);
            }
            Action::AnnotationTypeName | Action::AnnotationTypeNameGeneric => {
                self.parameters.clear();
                let generic = action == Action::AnnotationTypeNameGeneric;
                let name = parts[parts.len() - 1 - usize::from(generic)];
                let mut start = Value {
                    start: -1,
                    ..Value::default()
                };
                if let Some(modifiers) = parts.iter().find(|v| v.symbol < 0 && v.start >= 0) {
                    start.start = modifiers.start;
                }
                let at = parts.iter().find(|v| v.symbol == t::AT);
                let at = at.map_or(name.start, |v| v.start);
                self.new_type(TypeKind::Annotation, name, at, start);
            }
            Action::TypeNameGeneric | Action::RecordNameGeneric => {
                if let Some(id) = parts[0].declared {
                    self.type_header_name(id);
                }
                self.components |= action == Action::RecordNameGeneric;
            }
            Action::RecordName => self.components = true,
            Action::RecordRightParen => {
                if let Some(id) = self.header_type {
                    self.close_components(id);
                }
            }
            Action::ClassExtends => {
                if let Some(id) = self.header_type {
                    self.types[id].superclass = Some(last.end);
                    self.types[id].body_start = last.end + 1;
                    self.check_point = last.end + 1;
                }
            }
            Action::TypeImplements => {
                if let Some(id) = self.header_type {
                    self.list_types(id, last.end);
                }
            }
            Action::Permits => {
                if let Some(id) = self.header_type {
                    self.types[id].permits = Some(last.end);
                    self.types[id].body_start = last.end + 1;
                    self.items.clear();
                    self.check_point = last.end + 1;
                }
            }
            Action::TypeHeader => self.header_done(None),
            Action::ModuleHeader => {
                self.items.clear();
                self.check_point = last.end + 1;
                let element = self.create(Kind::Module, Some(self.element), 0);
                self.element = element;
                self.last_ignored = INVALID;
            }
            Action::TypeParameters => {
                if let Kind::Type(_) = self.elements[self.element].kind {
                    let end = self.parameters.last().map_or(value.end, |p| p.0);
                    self.elements[self.element].parameters = Some((value.start, end));
                }
            }
            Action::TypeParameterHeader => self.parameters.push((last.end, last.end)),
            Action::TypeParameterBound => {
                if let Some(parameter) = self.parameters.last_mut() {
                    parameter.1 = last.end;
                }
            }
            Action::ListedType => self.items.push(Item {
                kind: ItemKind::Listed,
                start: value.start,
                end: value.end,
                modifiers: 0,
                void: false,
            }),
            Action::Parameter => {
                let owner = self.enclosing(self.element, |k| matches!(k, Kind::Type(_)));
                if let Some(owner) = owner {
                    let annotations = &self.annotations;
                    let elements = &self.elements;
                    let consumed = |a: &usize| {
                        matches!(elements[*a].kind, Kind::Annotation(id)
                            if annotations[id].start >= parts[0].start
                                && annotations[id].start < parts[1].start)
                    };
                    let pending = elements[owner].pending.iter();
                    let kept = pending.filter(|a| !consumed(a)).copied().collect();
                    self.elements[owner].pending = kept;
                }
                let kind = match self.components {
                    true => ItemKind::Component,
                    false => ItemKind::Parameter,
                };
                let typed = !parts[0].empty && parts[0].start >= 0;
                self.items.push(Item {
                    kind,
                    start: parts[usize::from(!typed)].start,
                    end: last.end,
                    modifiers: parts[0].modifiers,
                    void: parts[1].void && !last.array,
                });
            }
            Action::MethodName | Action::MethodNameGeneric => {
                self.method_name(parts, false, action == Action::MethodNameGeneric);
            }
            Action::MethodNameAnnotation | Action::MethodNameGenericAnnotation => {
                self.method_name(parts, true, action == Action::MethodNameGenericAnnotation);
            }
            Action::MethodNameRecovery | Action::MethodNameGenericRecovery => {
                let annotation = self.in_annotation_type();
                let generic = action == Action::MethodNameGenericRecovery;
                self.method_name(parts, annotation, generic);
            }
            Action::ConstructorName => self.constructor_name(parts, false, false),
            Action::ConstructorNameGeneric => self.constructor_name(parts, false, true),
            Action::CompactName => self.constructor_name(parts, true, false),
            Action::MethodRightParen => {
                if let Some(id) = self.header_method {
                    self.close_parameters(id);
                }
            }
            Action::MethodDims => {
                if let Some(id) = self.header_method.filter(|_| !value.empty) {
                    self.methods[id].end = self.end_position;
                    if self.token == t::LBRACE {
                        self.methods[id].body_start = self.end_position + 1;
                    }
                    self.check_point = self.methods[id].body_start;
                }
            }
            Action::MethodThrows => {
                if let Some(id) = self.header_method {
                    self.throws(id, last.end);
                }
            }
            Action::MethodDefault => {
                if self
                    .header_method
                    .is_some_and(|m| self.methods[m].annotation)
                {
                    self.update_end_at(self.element, last.end);
                }
            }
            Action::MethodHeader | Action::ConstructorHeader => {
                self.header_done(self.header_method);
            }
            Action::EnumConstantName => {
                let accepted = match self.elements[self.element].kind {
                    Kind::Type(_) | Kind::Initializer(_) => true,
                    Kind::Field(id) => self.fields[id].kind == FieldKind::Constant,
                    _ => false,
                };
                if !accepted || self.last_ignored == t::DOT {
                    self.check_point = self.token_start();
                    self.restart = true;
                    return;
                }
                self.fields.push(Field {
                    kind: FieldKind::Constant,
                    modifiers: parts[0].modifiers,
                    void: false,
                    array: false,
                    initialized: false,
                    initialization_end: 0,
                    start: last.start,
                    end: last.end,
                    declared_start: parts[0].start,
                    declared_end: 0,
                    body_start: 0,
                    body_end: 0,
                });
                self.check_point = last.end + 1;
                self.element = self.add_field(self.element, self.fields.len() - 1, 0);
            }
            Action::EnumConstantHeader => {
                if self.token == t::LBRACE {
                    let start = self.token_start();
                    let body = self.scanner.end as i32;
                    let id = self.anonymous(start, start, body, true);
                    self.nest();
                    self.element = self.add_type(self.element, id);
                    self.check_point = body;
                    self.last_ignored = INVALID;
                    self.token = t::NONE;
                    return;
                }
                if self.token == t::SEMICOLON
                    && let Some(e) = self.enclosing(self.element, |k| matches!(k, Kind::Type(_)))
                {
                    self.elements[e].in_constants = false;
                }
                self.check_point = self.token_start();
                self.last_ignored = INVALID;
                self.restart = true;
            }
            Action::AllocationHeader => {
                if self.token == t::LBRACE {
                    let body = self.scanner.end as i32;
                    let id = self.anonymous(parts[0].start, self.right_paren, body, false);
                    self.check_point = body;
                    self.element = self.add_type(self.element, id);
                    self.last_ignored = INVALID;
                    self.token = t::NONE;
                    return;
                }
                self.check_point = self.token_start();
                self.restart = true;
            }
            Action::EnterAnonymous => {
                let body = self.scanner.end as i32;
                let start = self
                    .values
                    .iter()
                    .rposition(|v| v.symbol == t::NEW)
                    .and_then(|i| self.values.get(i + 1))
                    .map_or(body, |v| v.start);
                let id = self.anonymous(start, self.right_paren, body, false);
                self.items.clear();
                self.comments.clear();
                self.check_point = body;
                self.element = self.add_type(self.element, id);
                if let Kind::Annotation(_) = self.elements[self.element].kind {
                    self.ignore_opening = true;
                    self.elements[self.element].balance += 1;
                } else {
                    self.token = t::NONE;
                }
                self.last_ignored = INVALID;
            }
            Action::EnterVariable => self.enter_variable(),
            Action::ExitWithInitialization => {
                if let Some(&Variable::Field(id)) = self.variables.last().and_then(|v| v.last()) {
                    let at = self.values.len().wrapping_sub(2);
                    let end = self.values.get(at).map_or(self.end_statement, |v| v.end);
                    self.fields[id].initialized = true;
                    self.fields[id].initialization_end = end;
                    self.fields[id].declared_end = end;
                }
                self.exit_variable();
            }
            Action::ExitWithoutInitialization => {
                if let Kind::Field(id) = self.elements[self.element].kind
                    && self.end_statement > self.fields[id].end
                {
                    let end = self.end_statement;
                    self.update_end_at(self.element, end);
                }
                self.exit_variable();
            }
            Action::FieldDeclaration => {
                let end = self.flush_comments(self.end_statement);
                let all = self.variables.last_mut().map(std::mem::take);
                for variable in all.unwrap_or_default() {
                    if let Variable::Field(id) = variable {
                        self.fields[id].declared_end = end;
                    }
                }
                self.check_point = end + 1;
                if let Kind::Field(_) = self.elements[self.element].kind
                    && let Some(parent) = self.elements[self.element].parent
                {
                    self.element = parent;
                }
                self.restart = true;
            }
            Action::LocalDeclaration | Action::LocalStatement => {
                if let Some(all) = self.variables.last_mut() {
                    all.clear();
                }
            }
            Action::ImportName | Action::PackageName => {
                let name_end = match last.empty {
                    true => parts.iter().rev().find(|v| !v.empty).map_or(0, |v| v.end),
                    false => last.end,
                };
                let end = match self.token {
                    t::SEMICOLON => self.token_end(),
                    _ => name_end,
                };
                self.check_point = end + 1;
                if action == Action::ImportName {
                    self.element = self.add_import(self.element, value.start);
                    self.last_ignored = INVALID;
                }
                self.restart = true;
            }
            Action::ImportDeclaration => {
                let end = self.flush_comments(value.end);
                self.check_point = end + 1;
                self.element = self.add_import(self.element, value.start);
                self.last_ignored = INVALID;
                self.restart = true;
            }
            Action::StaticOnly => {
                let saved = self.modifiers_start;
                self.check_comment();
                if self.modifiers_start >= saved {
                    self.modifiers_start = saved;
                }
                value.start = match self.modifiers_start {
                    -1 => self.token_start(),
                    start => start,
                };
                value.end = self.scanner.end as i32;
                self.scanner.diet = self.diet == 0;
                self.enter(1);
                self.reset_modifiers();
                self.static_start = value.start;
            }
            Action::InstanceInitializer => self.enter(-1),
            Action::StaticInitializer => {
                self.enter(-1);
                let end = self.flush_comments(self.end_statement);
                self.fields.push(Field {
                    kind: FieldKind::Initializer,
                    modifiers: 0,
                    void: false,
                    array: false,
                    initialized: false,
                    initialization_end: 0,
                    start: last.start,
                    end: self.end_statement,
                    declared_start: parts[0].start,
                    declared_end: end,
                    body_start: parts[0].end,
                    body_end: self.end_position,
                });
                self.check_point = end;
                self.element = self.add_field(self.element, self.fields.len() - 1, 0);
                self.last_ignored = INVALID;
            }
            Action::NestedMethod => {
                self.scanner.diet = self.diet == 0;
                self.enter(1);
            }
            Action::MethodBody => self.enter(-1),
            Action::Diet => {
                self.check_comment();
                self.reset_modifiers();
                self.scanner.diet = self.diet == 0;
            }
            Action::ForceNoDiet => self.diet += 1,
            Action::RestoreDiet => self.diet -= 1,
            Action::NestedType => self.nest(),
            Action::NestedLambda => {
                self.nest();
                self.enter(1);
            }
            Action::BodyDone | Action::SwitchDone => self.unnest(),
            Action::LambdaExpression => {
                self.unnest();
                self.check_point = last.end + 1;
                self.elements[self.element].lambdas -= 1;
            }
            Action::Block => {
                if let Kind::Block(id) = self.elements[self.element].kind
                    && self.spans[id].start == value.start
                {
                    let end = self.end_statement;
                    self.update_end_at(self.element, end);
                }
            }
            Action::CatchHeader => {}
        }
    }

    fn update_unit(&mut self) {
        let members = self.elements[0].members.clone();
        if let Some(&last) = members.last()
            && let Kind::Type(id) = self.elements[last].kind
            && self.types[id].declared_end == 0
        {
            self.types[id].declared_end = self.unit_end;
            self.types[id].body_end = self.unit_end;
        }
        for member in members {
            self.finish_type(member, 0);
        }
    }

    fn attach_start(&self, e: usize, start: i32) -> i32 {
        self.elements[e].attached.map_or(start, |a| a.min(start))
    }

    fn finish_type(&mut self, e: usize, depth: usize) {
        let Kind::Type(id) = self.elements[e].kind else {
            return;
        };
        if depth >= MAX_TYPE_DEPTH {
            return;
        }
        let body_end = |this: &Recovery| match this.elements[e].body_end {
            0 => this.types[id].declared_end,
            end => end,
        };
        let mut last_end = self.types[id].body_start;
        self.types[id].declared_start = self.attach_start(e, self.types[id].declared_start);
        let members = self.elements[e].members.clone();
        if let Some(&last) = members.last()
            && let Kind::Type(member) = self.elements[last].kind
            && self.types[member].declared_end == 0
        {
            let end = body_end(self);
            self.types[member].declared_end = end;
            self.types[member].body_end = end;
        }
        for member in members {
            self.finish_type(member, depth + 1);
            if let Kind::Type(member) = self.elements[member].kind {
                last_end = last_end.max(self.types[member].declared_end);
            }
        }
        let fields = self.elements[e].fields.clone();
        for (i, &f) in fields.iter().enumerate() {
            let (Kind::Field(field) | Kind::Initializer(field)) = self.elements[f].kind else {
                continue;
            };
            if i + 1 == fields.len() && self.fields[field].declared_end == 0 {
                let mut end = body_end(self);
                if end == 0 && self.fields[field].end > 0 {
                    end = self.fields[field].end;
                    last_end = last_end.min(end);
                }
                self.fields[field].declared_end = end;
            }
            if let Kind::Field(_) = self.elements[f].kind {
                let start = self.attach_start(f, self.fields[field].declared_start);
                self.fields[field].declared_start = start;
            }
        }
        let declared = |&f: &usize| match self.elements[f].kind {
            Kind::Field(id) | Kind::Initializer(id) => Some(id),
            _ => None,
        };
        let declared: Vec<usize> = fields.iter().filter_map(declared).collect();
        for pair in declared.windows(2).rev() {
            if self.fields[pair[0]].declared_start == self.fields[pair[1]].declared_start {
                self.fields[pair[0]].declared_end = self.fields[pair[1]].declared_end;
            }
        }
        if let Some(&field) = declared.last() {
            last_end = last_end.max(self.fields[field].declared_end);
        }
        let methods = self.elements[e].methods.clone();
        for (i, &m) in methods.iter().enumerate() {
            let Kind::Method(method) = self.elements[m].kind else {
                continue;
            };
            if i + 1 == methods.len() && self.methods[method].declared_end == 0 {
                let end = body_end(self);
                self.methods[method].declared_end = end;
                self.methods[method].body_end = end;
            }
            let start = self.attach_start(m, self.methods[method].declared_start);
            let bodied = self.elements[m].body.is_some();
            let found = &mut self.methods[method];
            found.declared_start = start;
            if !bodied && found.declared_end == 0 {
                if found.end + 1 == found.body_start {
                    found.declared_end = found.end;
                    found.body_start = found.end;
                    found.body_end = found.end;
                } else {
                    found.declared_end = found.body_start;
                    found.body_end = found.body_start;
                }
            }
            last_end = last_end.max(found.declared_end);
        }
        if self.types[id].declared_end == 0 {
            self.types[id].declared_end = last_end;
            self.types[id].body_end = last_end;
        }
    }
}
