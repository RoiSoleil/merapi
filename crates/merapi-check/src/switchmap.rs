use std::sync::Arc;

use merapi_model::{
    ClassId, ClassInfo, ClassSource, EnclosingMethodInfo, Flags, Model, ModuleId, Nesting,
    PrimitiveType, Result, SourceCompleter, Type,
};
use merapi_span::{Symbol, TextSize};

use crate::enter::Sources;
use crate::ir::*;

#[derive(Default)]
pub struct SwitchMaps {
    pub class: Option<ClassId>,
    pub enums: Vec<(ClassId, Vec<Symbol>, TextSize)>,
    pub switches: Vec<TextSize>,
}

struct MapCompleter {
    enclosing: ClassId,
    major_version: u16,
    source_file: Option<Symbol>,
}

impl SourceCompleter for MapCompleter {
    fn complete(&self, model: &Model, class: ClassId) -> Result<ClassInfo> {
        Ok(ClassInfo {
            name: model.class_name(class),
            module: ModuleId::UNNAMED,
            package: model.class_package(class),
            major_version: self.major_version,
            minor_version: 0,
            flags: Flags(Flags::STATIC.0 | Flags::SYNTHETIC.0 | Flags::SUPER.0),
            simple_name: Symbol::intern(""),
            nesting: Nesting::Anonymous {
                enclosing: self.enclosing,
            },
            superclass: Some(Type::class(model.object_class())),
            interfaces: Box::new([]),
            type_params: Box::new([]),
            type_vars: Box::new([]),
            generic_signature: false,
            fields: Box::new([]),
            methods: Box::new([]),
            member_classes: Box::new([]),
            member_names: Box::new([]),
            enclosing_method: Some(EnclosingMethodInfo {
                class: self.enclosing,
                method: None,
            }),
            nest_host: None,
            nest_members: Box::new([]),
            permitted_subclasses: Box::new([]),
            record_components: Box::new([]),
            source_file: self.source_file,
            annotation_types: Box::new([]),
            type_annos: None,
            annotation_meta: Default::default(),
        })
    }
}

pub fn map_field_name(model: &Model, e: ClassId) -> Symbol {
    let name = model.class_name(e).as_str().replace(['/', '$'], "$");
    Symbol::intern(&format!("$SwitchMap${name}"))
}

impl Sources {
    pub(crate) fn define_synthetic_class(&self, model: &Model, top: usize) -> ClassId {
        let top_class = &self.classes()[top];
        let base = model.class_name(top_class.id).to_string();
        let module = model.class_module(top_class.id);
        let mut i = self.anon_next.get(&top).copied().unwrap_or(1);
        loop {
            let name = format!("{base}${i}");
            i += 1;
            if model.is_defined(module, &name) {
                continue;
            }
            let completer = MapCompleter {
                enclosing: top_class.id,
                major_version: self.options.major_version,
                source_file: self.files[top_class.file]
                    .path
                    .file_name()
                    .map(|n| Symbol::intern(&n.to_string_lossy())),
            };
            if let Ok(id) =
                model.define_class(module, &name, ClassSource::Source(Arc::new(completer)))
            {
                return id;
            }
        }
    }

    pub fn switch_map_label(
        &self,
        model: &Model,
        top: usize,
        enum_class: ClassId,
        constant: Option<Symbol>,
        switch_pos: TextSize,
    ) -> Option<(MemberRef, i32)> {
        let mut maps = self.switch_maps.lock();
        let entry = maps.entry(top).or_default();
        if entry.switches.last() != Some(&switch_pos) {
            entry.switches.push(switch_pos);
        }
        let class = match entry.class {
            Some(c) => c,
            None => {
                let id = self.define_synthetic_class(model, top);
                entry.class = Some(id);
                id
            }
        };
        let slot = match entry.enums.iter().position(|(e, _, _)| *e == enum_class) {
            Some(i) => i,
            None => {
                entry.enums.push((enum_class, Vec::new(), switch_pos));
                entry.enums.len() - 1
            }
        };
        let names = &mut entry.enums[slot].1;
        let label = match constant {
            None => 0,
            Some(constant) => match names.iter().position(|n| *n == constant) {
                Some(i) => i + 1,
                None => {
                    names.push(constant);
                    names.len()
                }
            },
        };
        Some((
            MemberRef {
                owner: class,
                name: map_field_name(model, enum_class),
                descriptor: Symbol::intern("[I"),
                owner_is_interface: false,
            },
            label as i32,
        ))
    }

    pub fn switch_map_unit(&self, model: &Model, top: usize) -> Option<ClassUnit> {
        let maps = self.switch_maps.lock();
        let entry = maps.get(&top)?;
        let class = entry.class?;
        let top_class = &self.classes()[top];
        let int = Type::Primitive(PrimitiveType::Int);
        let int_array = Type::array(int.clone());
        let nsfe = model.find("java/lang/NoSuchFieldError")?;
        let mut fields = Vec::new();
        let mut locals = Vec::new();
        let mut stmts = Vec::new();
        let mut ids = 0u32;
        for (e, _, pos) in &entry.enums {
            let name = map_field_name(model, *e);
            fields.push(FieldUnit {
                name,
                descriptor: Symbol::intern("[I"),
                flags: Flags(Flags::STATIC.0 | Flags::FINAL.0 | Flags::SYNTHETIC.0),
                constant: None,
                ty: int_array.clone(),
                has_init: true,
                pos: *pos,
                signature: None,
            });
        }
        let mut end_pos = TextSize::from(0);
        for (e, constants, switch_pos) in entry.enums.iter().rev() {
            let pos = *switch_pos;
            end_pos = pos;
            let field = MemberRef {
                owner: class,
                name: map_field_name(model, *e),
                descriptor: Symbol::intern("[I"),
                owner_is_interface: false,
            };
            let enum_ty = Type::class(*e);
            let enum_desc = enum_ty.descriptor(model);
            let map = || {
                Expr::new(
                    ExprKind::StaticField {
                        field,
                        named: false,
                        simple: false,
                    },
                    int_array.clone(),
                    pos,
                )
            };
            let values = Expr::new(
                ExprKind::Invoke {
                    kind: InvokeKind::Static,
                    receiver: None,
                    method: MemberRef {
                        owner: *e,
                        name: Symbol::intern("values"),
                        descriptor: Symbol::intern(&format!("()[{enum_desc}")),
                        owner_is_interface: false,
                    },
                    args: Vec::new(),
                    thrown: Box::new([]),
                    param_types: Box::new([]),
                },
                Type::array(enum_ty.clone()),
                pos,
            );
            let length = Expr::new(ExprKind::ArrayLength(Box::new(values)), int.clone(), pos);
            let array = Expr::new(
                ExprKind::NewArray { dims: vec![length] },
                int_array.clone(),
                pos,
            );
            stmts.push(Stmt {
                kind: StmtKind::Expr(Expr::new(
                    ExprKind::Assign {
                        target: Box::new(map()),
                        value: Box::new(array),
                    },
                    int_array.clone(),
                    pos,
                )),
                pos,
            });
            for (i, c) in constants.iter().enumerate() {
                let constant = Expr::new(
                    ExprKind::StaticField {
                        field: MemberRef {
                            owner: *e,
                            name: *c,
                            descriptor: Symbol::intern(&enum_desc),
                            owner_is_interface: false,
                        },
                        named: false,
                        simple: false,
                    },
                    enum_ty.clone(),
                    pos,
                );
                let ordinal = Expr::new(
                    ExprKind::Invoke {
                        kind: InvokeKind::Virtual,
                        receiver: Some(Box::new(constant)),
                        method: MemberRef {
                            owner: *e,
                            name: Symbol::intern("ordinal"),
                            descriptor: Symbol::intern("()I"),
                            owner_is_interface: false,
                        },
                        args: Vec::new(),
                        thrown: Box::new([]),
                        param_types: Box::new([]),
                    },
                    int.clone(),
                    pos,
                );
                let store = Expr::new(
                    ExprKind::Assign {
                        target: Box::new(Expr::new(
                            ExprKind::ArrayElement {
                                array: Box::new(map()),
                                index: Box::new(ordinal),
                            },
                            int.clone(),
                            pos,
                        )),
                        value: Box::new(Expr::constant(Const::Int(i as i32 + 1), int.clone(), pos)),
                    },
                    int.clone(),
                    pos,
                );
                let param = LocalId(locals.len() as u32);
                locals.push(LocalVar {
                    name: Symbol::intern("e"),
                    ty: Type::class(nsfe),
                    pos,
                    synthetic: false,
                    is_final: false,
                    constant: false,
                    kind: VarKind::CatchParam,
                    annos: Vec::new(),
                    decl_annos: Vec::new(),
                });
                ids += 1;
                stmts.push(Stmt {
                    kind: StmtKind::Try(Box::new(TryStmt {
                        id: ids,
                        resources: Vec::new(),
                        body: Block {
                            stmts: vec![Stmt {
                                kind: StmtKind::Expr(store),
                                pos,
                            }],
                            end: pos,
                        },
                        catches: vec![Catch {
                            param,
                            types: vec![(Type::class(nsfe), pos)],
                            annos: vec![Vec::new()],
                            body: Block::default(),
                            pos,
                        }],
                        finalizer: None,
                        end: pos,
                    })),
                    pos,
                });
            }
        }
        let nest = Nest {
            outer: Some(top_class.id),
            host: Some(top_class.id),
            enclosing_method: Some((top_class.id, None)),
            ..Nest::default()
        };
        Some(ClassUnit {
            class,
            name: model.class_name(class),
            flags: Flags(Flags::STATIC.0 | Flags::SYNTHETIC.0 | Flags::SUPER.0),
            superclass: Some(model.object_class()),
            interfaces: Vec::new(),
            fields,
            methods: Vec::new(),
            initializers: vec![Initializer::Block {
                is_static: true,
                locals,
                body: Block {
                    stmts,
                    end: end_pos,
                },
                pos: end_pos,
                frame: 0,
            }],
            constant_inits: Vec::new(),
            pruned_refs: true,
            label_refs: Vec::new(),
            label_classes: Vec::new(),
            lower_accesses: Vec::new(),
            moved_updates: Vec::new(),
            switches: entry.switches.clone(),
            init_order: vec![InitEntry {
                is_static: true,
                pos: end_pos,
                block: Some(0),
            }],
            uses_assert: false,
            assertions: None,
            preview: false,
            decl_pos: TextSize::from(0),
            start_pos: TextSize::from(0),
            file: self.files[top_class.file].file,
            source_file: self.files[top_class.file]
                .path
                .file_name()
                .map(|n| Symbol::intern(&n.to_string_lossy()))
                .unwrap_or_else(|| Symbol::intern("Unknown.java")),
            signature: None,
            nest,
            annotations: Default::default(),
            module: None,
            final_assigns: Vec::new(),
            init_return: None,
        })
    }
}

struct MappedSwitch<'u> {
    key: Vec<(u32, u32)>,
    field: Symbol,
    pos: TextSize,
    labels: Vec<&'u mut i32>,
}

fn map_field(selector: &Expr, map: ClassId) -> Option<Symbol> {
    match &selector.kind {
        ExprKind::ArrayElement { array, .. } => match &array.kind {
            ExprKind::StaticField { field, .. } if field.owner == map => Some(field.name),
            _ => None,
        },
        ExprKind::Conditional {
            then, otherwise, ..
        } => map_field(then, map).or_else(|| map_field(otherwise, map)),
        ExprKind::Let { expr, .. } | ExprKind::Convert { expr, .. } => map_field(expr, map),
        _ => None,
    }
}

struct Collector<'u, 'm> {
    model: &'m Model,
    keeps_classes: bool,
    map: ClassId,
    prefix: Vec<(u32, u32)>,
    found: Vec<MappedSwitch<'u>>,
}

impl<'u> Collector<'u, '_> {
    fn defs(&self) -> crate::lower::ClassDefScan<'_> {
        crate::lower::ClassDefScan {
            model: self.model,
            scan_lambdas: true,
        }
    }

    fn drops_expr(&self, e: &Expr) -> bool {
        !self.keeps_classes || !self.defs().class_def_in_expr(e)
    }

    fn drops_stmt(&self, s: &Stmt) -> bool {
        !self.keeps_classes || !self.defs().class_def_in_stmt(s)
    }

    fn switch(&mut self, sw: &'u mut SwitchStmt) {
        let field = map_field(&sw.selector, self.map);
        self.expr(&mut sw.selector);
        let mut labels = Vec::new();
        for case in &mut sw.cases {
            if field.is_some() {
                labels.extend(case.labels.iter_mut().filter_map(|(c, _)| match c {
                    Const::Int(v) if *v > 0 => Some(v),
                    _ => None,
                }));
            }
            if let Some(guard) = &mut case.guard {
                self.expr(guard);
            }
            for s in &mut case.stmts {
                self.stmt(s);
            }
        }
        if let Some(field) = field {
            let mut key = self.prefix.clone();
            key.push((0, sw.end.into()));
            self.found.push(MappedSwitch {
                key,
                field,
                pos: sw.pos,
                labels,
            });
        }
    }

    fn expr(&mut self, e: &'u mut Expr) {
        if !matches!(
            e.kind,
            ExprKind::Switch(_)
                | ExprKind::Let { .. }
                | ExprKind::Lambda(_)
                | ExprKind::Conditional { .. }
        ) {
            e.for_each_child_mut(&mut |c| self.expr(c));
            return;
        }
        match &mut e.kind {
            ExprKind::Switch(sw) => self.switch(sw),
            ExprKind::Let { stmts, expr } => {
                stmts.iter_mut().for_each(|s| self.stmt(s));
                self.expr(expr);
            }
            ExprKind::Conditional {
                cond,
                then,
                otherwise,
                ..
            } => {
                let value = cond.constant.as_ref().and_then(Const::as_bool);
                self.expr(cond);
                if value != Some(false) || !self.drops_expr(then) {
                    self.expr(then);
                }
                if value != Some(true) || !self.drops_expr(otherwise) {
                    self.expr(otherwise);
                }
            }
            ExprKind::Lambda(l) => l.body.stmts.iter_mut().for_each(|s| self.stmt(s)),
            _ => {}
        }
    }

    fn stmt(&mut self, s: &'u mut Stmt) {
        if !matches!(s.kind, StmtKind::Switch(_) | StmtKind::If { .. }) {
            for part in s.parts_mut() {
                match part {
                    crate::walk::PartMut::Expr(e) => self.expr(e),
                    crate::walk::PartMut::Stmt(s) => self.stmt(s),
                }
            }
            return;
        }
        match &mut s.kind {
            StmtKind::Switch(sw) => self.switch(sw),
            StmtKind::If {
                cond,
                then,
                otherwise,
            } => {
                let value = cond.constant.as_ref().and_then(Const::as_bool);
                self.expr(cond);
                if value != Some(false) || !self.drops_stmt(then) {
                    self.stmt(then);
                }
                if let Some(otherwise) = otherwise
                    && (value != Some(true) || !self.drops_stmt(otherwise))
                {
                    self.stmt(otherwise);
                }
            }
            _ => {}
        }
    }
}

fn is_lambda(name: Symbol) -> bool {
    name.as_str().starts_with("lambda$")
}

fn lambda_index(units: &[ClassUnit], class: ClassId, method: (Symbol, Symbol)) -> Option<u32> {
    let unit = units.iter().find(|u| u.class == class)?;
    unit.methods
        .iter()
        .position(|m| (m.name, m.descriptor) == method)
        .map(|i| i as u32)
}

fn class_prefix(units: &[ClassUnit], class: ClassId, depth: u32) -> Vec<(u32, u32)> {
    let Some(unit) = units.iter().find(|u| u.class == class) else {
        return Vec::new();
    };
    let Some(outer) = unit.nest.outer.filter(|_| depth < 64) else {
        return Vec::new();
    };
    let mut prefix = class_prefix(units, outer, depth + 1);
    if let Some((owner, Some(method))) = unit.nest.enclosing_method
        && is_lambda(method.0)
        && let Some(i) = lambda_index(units, owner, method)
    {
        prefix.push((1, i));
    }
    prefix
}

pub fn order_switch_maps(model: &Model, units: &mut [ClassUnit], javac: u32) {
    let Some(at) = units.iter().position(|u| {
        u.flags.contains(Flags::SYNTHETIC)
            && u.fields
                .iter()
                .any(|f| f.name.as_str().starts_with("$SwitchMap$"))
    }) else {
        return;
    };
    let map = units[at].class;
    let mut switches = std::mem::take(&mut units[at].switches);
    switches.sort_unstable();
    switches.dedup();
    if switches.len() < 2 {
        return;
    }
    let maps_in = |from: TextSize, to: TextSize| {
        let next = switches.partition_point(|&pos| pos < from);
        switches.get(next).is_some_and(|&pos| pos <= to)
    };
    let lambdas_first = javac < crate::lambda_to_method::LOWER_BEFORE_LAMBDAS_SINCE;
    let prefixes: Vec<Vec<(u32, u32)>> = units
        .iter()
        .map(|u| match lambdas_first {
            true => class_prefix(units, u.class, 0),
            false => Vec::new(),
        })
        .collect();
    let mut found = Vec::new();
    for (i, unit) in units.iter_mut().enumerate() {
        if i == at {
            continue;
        }
        let mut c = Collector {
            model,
            keeps_classes: javac >= crate::lower::GUARDED_CLASSES_SINCE,
            map,
            prefix: prefixes[i].clone(),
            found: Vec::new(),
        };
        for init in &mut unit.initializers {
            match init {
                Initializer::Field { value, start, .. } => {
                    if maps_in(*start, TextSize::from(u32::MAX)) {
                        c.expr(value);
                    }
                }
                Initializer::Block { body, pos, .. } => {
                    if maps_in(*pos, body.end) {
                        body.stmts.iter_mut().for_each(|s| c.stmt(s));
                    }
                }
            }
        }
        let mut last = c.found.len();
        for (mi, m) in unit.methods.iter_mut().enumerate() {
            let Some(body) = &mut m.body else {
                continue;
            };
            if !is_lambda(m.name) && !maps_in(m.pos, body.end) {
                continue;
            }
            body.stmts.iter_mut().for_each(|s| c.stmt(s));
            if lambdas_first && is_lambda(m.name) {
                let depth = c.prefix.len();
                for s in &mut c.found[last..] {
                    s.key.insert(depth, (1, mi as u32));
                }
            }
            last = c.found.len();
        }
        found.extend(c.found);
    }
    found.sort_by(|a, b| a.key.cmp(&b.key));
    let mut order: Vec<(Symbol, TextSize, Vec<i32>)> = Vec::new();
    for s in &mut found {
        let slot = match order.iter().position(|(f, _, _)| *f == s.field) {
            Some(slot) => slot,
            None => {
                order.push((s.field, s.pos, Vec::new()));
                order.len() - 1
            }
        };
        let old = &mut order[slot].2;
        for label in &mut s.labels {
            let i = match old.iter().position(|v| *v == **label) {
                Some(i) => i,
                None => {
                    old.push(**label);
                    old.len() - 1
                }
            };
            **label = i as i32 + 1;
        }
    }
    drop(found);
    if order.is_empty() {
        return;
    }
    reorder_map(&mut units[at], &order);
}

fn assigned_field(s: &Stmt) -> Option<Symbol> {
    match &s.kind {
        StmtKind::Expr(Expr {
            kind: ExprKind::Assign { target, .. },
            ..
        }) => match &target.kind {
            ExprKind::StaticField { field, .. } => Some(field.name),
            _ => None,
        },
        _ => None,
    }
}

fn move_expr(e: &mut Expr, pos: TextSize, label: i32) {
    e.pos = pos;
    if let ExprKind::Assign { target, value } = &mut e.kind
        && matches!(target.kind, ExprKind::ArrayElement { .. })
    {
        value.constant = Some(Const::Int(label));
    }
    e.for_each_child_mut(&mut |c| move_expr(c, pos, label));
}

fn move_stmt(s: &mut Stmt, pos: TextSize, label: i32, locals: &mut [LocalVar]) {
    s.pos = pos;
    match &mut s.kind {
        StmtKind::Try(t) => {
            t.end = pos;
            t.body.end = pos;
            for s in &mut t.body.stmts {
                move_stmt(s, pos, label, locals);
            }
            for c in &mut t.catches {
                c.pos = pos;
                locals[c.param.index()].pos = pos;
                c.types.iter_mut().for_each(|(_, at)| *at = pos);
            }
        }
        StmtKind::Expr(e) => move_expr(e, pos, label),
        _ => {}
    }
}

fn reorder_map(unit: &mut ClassUnit, order: &[(Symbol, TextSize, Vec<i32>)]) {
    let Some(Initializer::Block {
        body, locals, pos, ..
    }) = unit.initializers.first_mut()
    else {
        return;
    };
    let mut groups: Vec<(Symbol, Vec<Stmt>)> = Vec::new();
    for s in std::mem::take(&mut body.stmts) {
        match assigned_field(&s) {
            Some(field) => groups.push((field, vec![s])),
            None => {
                if let Some((_, stmts)) = groups.last_mut() {
                    stmts.push(s);
                }
            }
        }
    }
    let mut fields = Vec::with_capacity(unit.fields.len());
    let mut blocks = Vec::with_capacity(groups.len());
    for (name, at, labels) in order {
        if let Some(i) = unit.fields.iter().position(|f| f.name == *name) {
            let mut field = unit.fields.remove(i);
            field.pos = *at;
            fields.push(field);
        }
        if let Some(i) = groups.iter().position(|(f, _)| f == name) {
            let mut stmts: Vec<Option<Stmt>> = groups.remove(i).1.into_iter().map(Some).collect();
            let mut block = Vec::with_capacity(stmts.len());
            for (new, old) in std::iter::once(0).chain(labels.iter().copied()).enumerate() {
                if let Some(mut s) = stmts.get_mut(old as usize).and_then(Option::take) {
                    move_stmt(&mut s, *at, new as i32, locals);
                    block.push(s);
                }
            }
            blocks.push(block);
        }
    }
    unit.fields = fields;
    body.stmts = blocks.into_iter().rev().flatten().collect();
    if let Some((_, at, _)) = order.first() {
        body.end = *at;
        *pos = *at;
    }
}
