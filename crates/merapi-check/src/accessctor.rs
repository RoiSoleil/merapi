use std::sync::Arc;

use merapi_model::{
    ClassId, ClassInfo, ClassSource, EnclosingMethodInfo, Flags, Model, Nesting, Result,
    SourceCompleter, Type,
};
use merapi_span::{Symbol, TextSize};
use rustc_hash::FxHashMap;

use crate::ir::*;
use crate::lower::descriptor_types;

struct TagCompleter {
    enclosing: ClassId,
    major_version: u16,
    source_file: Symbol,
}

impl SourceCompleter for TagCompleter {
    fn complete(&self, model: &Model, class: ClassId) -> Result<ClassInfo> {
        Ok(ClassInfo {
            name: model.class_name(class),
            module: model.class_module(self.enclosing),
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
            source_file: Some(self.source_file),
            annotation_types: Box::new([]),
            type_annos: None,
            annotation_meta: Default::default(),
        })
    }
}

fn ctor_of(e: &Expr) -> Option<MemberRef> {
    match &e.kind {
        ExprKind::New { ctor, .. } => Some(*ctor),
        ExprKind::Invoke { method, .. } if method.name.as_str() == "<init>" => Some(*method),
        _ => None,
    }
}

fn visit_unit(unit: &ClassUnit, f: &mut dyn FnMut(&Expr)) {
    let mut visit = |e: &Expr| f(e);
    for m in &unit.methods {
        if let Some(b) = &m.body {
            crate::nested::walk_stmts(&b.stmts, &mut |e, _| visit(e));
        }
    }
    for init in &unit.initializers {
        match init {
            Initializer::Field { value, .. } => {
                crate::nested::walk_expr(value, false, &mut |e, _| visit(e))
            }
            Initializer::Block { body, .. } => {
                crate::nested::walk_stmts(&body.stmts, &mut |e, _| visit(e))
            }
        }
    }
}

struct Retarget<'a> {
    current: ClassId,
    access: &'a FxHashMap<MemberRef, MemberRef>,
    tag: &'a Type,
}

impl Retarget<'_> {
    fn expr(&self, e: &mut Expr) {
        if let ExprKind::Lambda(l) = &mut e.kind {
            for s in l.body.stmts.iter_mut() {
                self.stmt(s);
            }
            return;
        }
        e.for_each_child_mut(&mut |c| self.expr(c));
        let pos = e.pos;
        let null = || Expr::new(ExprKind::Null, self.tag.clone(), pos);
        match &mut e.kind {
            ExprKind::New {
                ctor,
                args,
                param_types,
                ..
            } if ctor.owner != self.current => {
                if let Some(a) = self.access.get(ctor) {
                    *ctor = *a;
                    args.push(null());
                    let mut p = param_types.to_vec();
                    p.push(self.tag.clone());
                    *param_types = p.into_boxed_slice();
                }
            }
            ExprKind::Invoke {
                method,
                args,
                param_types,
                ..
            } if method.name.as_str() == "<init>" && method.owner != self.current => {
                if let Some(a) = self.access.get(method) {
                    *method = *a;
                    args.push(null());
                    let mut p = param_types.to_vec();
                    p.push(self.tag.clone());
                    *param_types = p.into_boxed_slice();
                }
            }
            _ => {}
        }
    }

    fn stmt(&self, s: &mut Stmt) {
        s.for_each_part_mut(&mut |e| self.expr(e), &mut |st| self.stmt(st));
    }
}

fn tag_class(model: &Model, units: &mut Vec<ClassUnit>, top: usize, major_version: u16) -> ClassId {
    let top_class = units[top].class;
    let base = model.class_name(top_class).to_string();
    let module = model.class_module(top_class);
    for i in 1.. {
        let name = format!("{base}${i}");
        if let Some(u) = units.iter().find(|u| u.name.as_str() == name) {
            let anonymous = model
                .complete(u.class)
                .is_ok_and(|info| matches!(info.nesting, Nesting::Anonymous { .. }));
            if anonymous {
                return u.class;
            }
            continue;
        }
        if model.is_defined(module, &name) {
            continue;
        }
        let completer = TagCompleter {
            enclosing: top_class,
            major_version,
            source_file: units[top].source_file,
        };
        let Ok(id) = model.define_class(module, &name, ClassSource::Source(Arc::new(completer)))
        else {
            continue;
        };
        let pos = TextSize::from(0);
        units.push(ClassUnit {
            class: id,
            name: model.class_name(id),
            flags: Flags(Flags::STATIC.0 | Flags::SYNTHETIC.0 | Flags::SUPER.0),
            superclass: Some(model.object_class()),
            interfaces: Vec::new(),
            fields: Vec::new(),
            methods: Vec::new(),
            initializers: Vec::new(),
            constant_inits: Vec::new(),
            pruned_refs: true,
            label_refs: Vec::new(),
            label_classes: Vec::new(),
            lower_accesses: Vec::new(),
            moved_updates: Vec::new(),
            switches: Vec::new(),
            init_order: Vec::new(),
            uses_assert: false,
            assertions: None,
            preview: false,
            decl_pos: pos,
            start_pos: pos,
            file: units[top].file,
            source_file: units[top].source_file,
            signature: None,
            nest: Nest {
                outer: Some(top_class),
                host: Some(top_class),
                enclosing_method: Some((top_class, None)),
                ..Nest::default()
            },
            annotations: Default::default(),
            module: None,
            final_assigns: Vec::new(),
            init_return: None,
        });
        units[top].nest.members.push(id);
        return id;
    }
    unreachable!()
}

fn access_body(
    model: &Model,
    owner: ClassId,
    ctor: &MemberRef,
    access: &MemberRef,
    pos: TextSize,
) -> MethodUnit {
    let (params, _) = descriptor_types(model, Some(owner), access.descriptor.as_str());
    let locals: Vec<LocalVar> = params
        .iter()
        .enumerate()
        .map(|(i, t)| LocalVar {
            name: Symbol::intern(&format!("x{i}")),
            ty: t.clone(),
            pos,
            synthetic: false,
            is_final: false,
            constant: false,
            kind: VarKind::Param,
            annos: Vec::new(),
            decl_annos: Vec::new(),
        })
        .collect();
    let ids: Vec<LocalId> = (0..params.len()).map(|i| LocalId(i as u32)).collect();
    let (ctor_params, _) = descriptor_types(model, Some(ctor.owner), ctor.descriptor.as_str());
    let args: Vec<Expr> = (0..ctor_params.len())
        .map(|i| Expr::new(ExprKind::Local(LocalId(i as u32)), params[i].clone(), pos))
        .collect();
    let call = Expr::new(
        ExprKind::Invoke {
            kind: InvokeKind::Special,
            receiver: Some(Box::new(Expr::new(ExprKind::This, Type::class(owner), pos))),
            method: *ctor,
            args,
            thrown: Box::new([]),
            param_types: ctor_params.into_boxed_slice(),
        },
        Type::Void,
        pos,
    );
    MethodUnit {
        name: ctor.name,
        descriptor: access.descriptor,
        flags: Flags::SYNTHETIC,
        kind: MethodKind::Constructor {
            calls_this: true,
            generated: true,
            implicit: false,
        },
        ret: Type::Void,
        params: ids,
        locals,
        body: Some(Block {
            stmts: vec![
                Stmt {
                    kind: StmtKind::Expr(call),
                    pos,
                },
                Stmt {
                    kind: StmtKind::Return(None),
                    pos,
                },
            ],
            end: pos,
        }),
        pos,
        header_end: pos,
        body_pos: pos,
        throws: Vec::new(),
        signature: None,
        frame: 0,
        param_flags: Vec::new(),
        param_names: Vec::new(),
        param_annos: Vec::new(),
    }
}

fn directly_or_indirectly_local(model: &Model, class: ClassId) -> bool {
    let mut c = class;
    loop {
        match model.complete(c).map(|i| i.nesting) {
            Ok(Nesting::Local { .. } | Nesting::Anonymous { .. }) => return true,
            Ok(Nesting::Member { outer }) => c = outer,
            _ => return false,
        }
    }
}

pub fn access_constructors(
    model: &Model,
    units: &mut Vec<ClassUnit>,
    major_version: u16,
) -> (
    FxHashMap<MemberRef, MemberRef>,
    FxHashMap<MemberRef, MethodUnit>,
) {
    let mut found: Vec<(TextSize, MemberRef)> = Vec::new();
    for u in units.iter() {
        let current = u.class;
        visit_unit(u, &mut |e| {
            if let Some(m) = ctor_of(e)
                && m.owner != current
            {
                found.push((e.pos, m));
            }
        });
    }
    found.sort_by_key(|(pos, _)| *pos);
    let mut used: Vec<MemberRef> = Vec::new();
    for &(_, m) in &found {
        if !used.contains(&m) {
            used.push(m);
        }
    }
    used.retain(|m| {
        units.iter().any(|u| {
            u.class == m.owner
                && u.methods.iter().any(|x| {
                    x.name == m.name
                        && x.descriptor == m.descriptor
                        && x.flags.contains(Flags::PRIVATE)
                })
        })
    });
    let (relaxed, used): (Vec<MemberRef>, Vec<MemberRef>) = used
        .into_iter()
        .partition(|m| directly_or_indirectly_local(model, m.owner));
    for u in units.iter_mut() {
        for x in u.methods.iter_mut() {
            if relaxed
                .iter()
                .any(|m| m.owner == u.class && m.name == x.name && m.descriptor == x.descriptor)
            {
                x.flags = Flags(x.flags.0 & !Flags::PRIVATE.0);
            }
        }
    }
    if used.is_empty() {
        return Default::default();
    }
    let Some(top) = units
        .iter()
        .position(|u| u.nest.host.is_none())
        .or_else(|| (!units.is_empty()).then_some(0))
    else {
        return Default::default();
    };
    let tag = tag_class(model, units, top, major_version);
    let tag_ty = Type::class(tag);
    let tag_desc = format!("L{};", model.class_name(tag));
    let mut access: FxHashMap<MemberRef, MemberRef> = FxHashMap::default();
    let mut bodies: FxHashMap<MemberRef, MethodUnit> = FxHashMap::default();
    for m in &used {
        let d = m.descriptor.as_str();
        let close = d.find(')').unwrap_or(d.len());
        let descriptor = Symbol::intern(&format!("{}{tag_desc}{}", &d[..close], &d[close..]));
        let a = MemberRef { descriptor, ..*m };
        access.insert(*m, a);
        if let Some(u) = units.iter().find(|u| u.class == m.owner) {
            let pos = u.decl_pos;
            let throws = u
                .methods
                .iter()
                .find(|x| x.name == m.name && x.descriptor == m.descriptor)
                .map(|x| x.throws.clone())
                .unwrap_or_default();
            let mut body = access_body(model, u.class, m, &a, pos);
            body.throws = throws;
            bodies.insert(*m, body);
        }
    }
    for u in units.iter_mut() {
        let rw = Retarget {
            current: u.class,
            access: &access,
            tag: &tag_ty,
        };
        for init in u.initializers.iter_mut() {
            match init {
                Initializer::Field { value, .. } => rw.expr(value),
                Initializer::Block { body, .. } => body.stmts.iter_mut().for_each(|s| rw.stmt(s)),
            }
        }
        for m in u.methods.iter_mut() {
            if let Some(b) = &mut m.body {
                b.stmts.iter_mut().for_each(|s| rw.stmt(s));
            }
        }
    }
    let originals = access.iter().map(|(m, a)| (*a, *m)).collect();
    (originals, bodies)
}
