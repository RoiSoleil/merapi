use merapi_diag::Diagnostic;
use merapi_model::Model;
use merapi_span::{TextRange, TextSize};
use rustc_hash::FxHashMap;

use crate::enter::{NestKind, Sources};
use merapi_syntax::ast::AstNode;

struct Class {
    range: TextRange,
    superclass: Option<usize>,
    foreign: Option<usize>,
    owner: Option<usize>,
    parent: usize,
    children: Vec<usize>,
    stream: Vec<Event>,
    reported: bool,
    done: bool,
}

enum Event {
    Report(Box<Diagnostic>),
    Enter(usize),
}

struct Order {
    classes: Vec<Class>,
    out: Vec<Diagnostic>,
    pauses: Vec<(usize, usize)>,
}

impl Order {
    fn innermost(&self, pos: TextSize) -> usize {
        let mut current = 0;
        while let Some(&child) = self.classes[current].children.iter().find(|&&c| {
            let range = self.classes[c].range;
            range.start() <= pos && pos < range.end()
        }) {
            current = child;
        }
        current
    }

    fn attribute(&mut self, class: usize) {
        if let Some(superclass) = self.classes[class].foreign.take() {
            self.pauses.push((self.out.len(), superclass));
        }
        if let Some(superclass) = self.classes[class].superclass
            && !self.classes[superclass].done
        {
            self.attribute(superclass);
        }
        if let Some(owner) = self.classes[class].owner
            && !self.classes[owner].done
        {
            self.attribute(owner);
        }
        if std::mem::replace(&mut self.classes[class].done, true) {
            return;
        }
        for event in std::mem::take(&mut self.classes[class].stream) {
            match event {
                Event::Report(d) => self.out.push(*d),
                Event::Enter(child) => self.attribute(child),
            }
        }
    }
}

pub fn sort_attribution(
    model: &Model,
    sources: &Sources,
    top: usize,
    in_file: &[usize],
    diagnostics: Vec<Diagnostic>,
    foreign: impl Fn(usize) -> bool,
) -> (Vec<Diagnostic>, Vec<(usize, usize)>) {
    let file = sources.classes()[top].file;
    let range = sources.classes()[top].node.range;
    let mut members: Vec<usize> = in_file
        .iter()
        .copied()
        .filter(|&c| range.contains_range(sources.classes()[c].node.range))
        .collect();
    members.sort_by_key(|&c| {
        let range = sources.classes()[c].node.range;
        (range.start(), std::cmp::Reverse(range.end()))
    });
    let slots: FxHashMap<usize, usize> = members.iter().enumerate().map(|(s, &c)| (c, s)).collect();
    let superclass = |c: usize| {
        let info = model.complete(sources.classes()[c].id).ok()?;
        sources.class_index(info.superclass_id()?)
    };
    let named: Vec<Option<usize>> = members.iter().map(|&c| superclass(c)).collect();
    let supers: Vec<Option<usize>> = named.iter().map(|c| slots.get(&(*c)?).copied()).collect();
    let foreigners: Vec<Option<usize>> = named
        .iter()
        .enumerate()
        .map(|(slot, c)| c.filter(|c| slot > 0 && !slots.contains_key(c) && foreign(*c)))
        .collect();
    let paused = foreigners.iter().any(Option::is_some);
    if !paused && (diagnostics.len() < 2 || supers.iter().all(Option::is_none)) {
        return (diagnostics, Vec::new());
    }
    let mut order = Order {
        classes: Vec::with_capacity(members.len()),
        out: Vec::with_capacity(diagnostics.len()),
        pauses: Vec::new(),
    };
    for (slot, (&c, superclass)) in members.iter().zip(supers).enumerate() {
        let class = &sources.classes()[c];
        let mut parent = 0;
        if slot > 0 {
            parent = order.innermost(class.node.range.start());
            order.classes[parent].children.push(slot);
        }
        let owner = class.outer.filter(|_| class.kind == NestKind::Member);
        order.classes.push(Class {
            range: class.node.range,
            superclass,
            foreign: foreigners[slot],
            owner: owner.and_then(|o| slots.get(&o).copied()),
            parent,
            children: Vec::new(),
            stream: Vec::new(),
            reported: false,
            done: false,
        });
    }
    let file = sources.files[file].file;
    let mut entered = vec![false; order.classes.len()];
    for d in &diagnostics {
        let label = d.primary.as_ref().filter(|l| l.span.file == file);
        let mut class = label.map_or(0, |l| order.innermost(l.span.range.start()));
        while !std::mem::replace(&mut order.classes[class].reported, true) {
            class = order.classes[class].parent;
        }
    }
    for d in diagnostics {
        let label = d.primary.as_ref().filter(|l| l.span.file == file);
        let target = label.map_or(0, |l| order.innermost(l.span.range.start()));
        let mut path = vec![target];
        while let Some(&child) = path.last()
            && child != 0
        {
            path.push(order.classes[child].parent);
        }
        for pair in path.windows(2).rev() {
            let (child, parent) = (pair[0], pair[1]);
            let start = order.classes[child].range.start();
            enter_before(&mut order, &mut entered, parent, start);
            if !std::mem::replace(&mut entered[child], true) {
                order.classes[parent].stream.push(Event::Enter(child));
            }
        }
        if let Some(l) = label {
            enter_before(&mut order, &mut entered, target, l.span.range.start());
        }
        order.classes[target]
            .stream
            .push(Event::Report(Box::new(d)));
    }
    for class in 0..order.classes.len() {
        enter_before(&mut order, &mut entered, class, TextSize::from(u32::MAX));
    }
    order.attribute(0);
    (order.out, order.pauses)
}

fn enter_before(order: &mut Order, entered: &mut [bool], class: usize, pos: TextSize) {
    for i in 0..order.classes[class].children.len() {
        let child = order.classes[class].children[i];
        let silent = !order.classes[child].reported;
        if silent && order.classes[child].range.end() <= pos && !entered[child] {
            entered[child] = true;
            order.classes[class].stream.push(Event::Enter(child));
        }
    }
}

fn deprecation_annotation_warning(d: &Diagnostic) -> bool {
    d.severity == merapi_diag::Severity::Warning
        && matches!(d.lint, Some("deprecation" | "removal"))
        && (d.key == crate::messages::HAS_BEEN_DEPRECATED
            || d.key == crate::messages::HAS_BEEN_DEPRECATED_FOR_REMOVAL)
}

pub fn order_class_annotations(
    sources: &Sources,
    top: usize,
    annotate: &mut Vec<Diagnostic>,
    header: &mut Vec<Diagnostic>,
) -> Vec<Diagnostic> {
    let top_class = &sources.classes()[top];
    if matches!(
        top_class.node.kind,
        merapi_syntax::SyntaxKind::PACKAGE_DECL | merapi_syntax::SyntaxKind::MODULE_DECL
    ) {
        return Vec::new();
    }
    let top_range = top_class.node.range;
    let file = top_class.file;
    let mut classes: Vec<(usize, TextRange)> = sources
        .classes()
        .iter()
        .enumerate()
        .filter(|(_, c)| c.file == file && top_range.contains_range(c.node.range))
        .map(|(i, c)| (i, c.node.range))
        .collect();
    if classes.len() <= 1 && annotate.iter().all(|d| !deprecation_annotation_warning(d)) {
        return Vec::new();
    }
    classes.sort_by_key(|&(_, r)| (r.start(), std::cmp::Reverse(r.end())));
    let preorder: FxHashMap<usize, usize> = classes
        .iter()
        .enumerate()
        .map(|(p, &(i, _))| (i, p))
        .collect();
    let member_ranges: FxHashMap<usize, Vec<TextRange>> = classes
        .iter()
        .map(|&(i, _)| {
            let ranges = sources
                .members(i)
                .into_iter()
                .filter(|m| {
                    !matches!(
                        m,
                        merapi_syntax::ast::Member::ClassDecl(_)
                            | merapi_syntax::ast::Member::InterfaceDecl(_)
                            | merapi_syntax::ast::Member::EnumDecl(_)
                            | merapi_syntax::ast::Member::RecordDecl(_)
                            | merapi_syntax::ast::Member::AnnotationTypeDecl(_)
                    )
                })
                .map(|m| m.syntax().text_range())
                .collect();
            (i, ranges)
        })
        .collect();
    let target = |pos: TextSize| -> Option<usize> {
        classes
            .iter()
            .filter(|(_, r)| r.start() <= pos && pos < r.end())
            .max_by_key(|(_, r)| r.start())
            .map(|&(i, _)| i)
    };
    let position = |d: &Diagnostic| d.primary.as_ref().map(|l| l.span.range.start());
    let in_member = |class: usize, pos: TextSize| {
        member_ranges
            .get(&class)
            .is_some_and(|rs| rs.iter().any(|r| r.contains(pos)))
    };
    let mut class_annotations = Vec::new();
    annotate.retain(|d| {
        if !deprecation_annotation_warning(d) {
            return true;
        }
        let Some(pos) = position(d) else {
            return true;
        };
        let Some(class) = target(pos) else {
            return true;
        };
        if in_member(class, pos) {
            return true;
        }
        class_annotations.push((class, d.clone()));
        false
    });
    let mut member_annotations = Vec::new();
    annotate.retain(|d| {
        if !deprecation_annotation_warning(d) {
            return true;
        }
        let Some(pos) = position(d) else {
            return true;
        };
        let Some(class) = target(pos) else {
            return true;
        };
        if in_member(class, pos) {
            member_annotations.push((class, pos, d.clone()));
            return false;
        }
        true
    });
    if class_annotations.is_empty() && member_annotations.is_empty() {
        return Vec::new();
    }
    let mut events: Vec<((usize, u8, usize), Diagnostic)> = Vec::new();
    let mut seq = 0usize;
    for d in header.drain(..) {
        let class = position(&d).and_then(target).unwrap_or(top);
        let slot = position(&d).map_or(0, |pos| u8::from(in_member(class, pos)) * 2);
        events.push(((preorder.get(&class).copied().unwrap_or(0), slot, seq), d));
        seq += 1;
    }
    for (class, d) in class_annotations {
        events.push(((preorder.get(&class).copied().unwrap_or(0), 1, seq), d));
        seq += 1;
    }
    events.sort_by_key(|(key, _)| *key);
    header.extend(events.into_iter().map(|(_, d)| d));
    member_annotations
        .sort_by_key(|&(class, pos, _)| (preorder.get(&class).copied().unwrap_or(0), pos));
    member_annotations.into_iter().map(|(_, _, d)| d).collect()
}
