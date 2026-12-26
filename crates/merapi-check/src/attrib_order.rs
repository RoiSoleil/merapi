use merapi_diag::Diagnostic;
use merapi_model::Model;
use merapi_span::{TextRange, TextSize};
use rustc_hash::FxHashMap;

use crate::enter::{NestKind, Sources};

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
    let supers: Vec<Option<usize>> = named
        .iter()
        .map(|c| slots.get(&(*c)?).copied())
        .collect();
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
