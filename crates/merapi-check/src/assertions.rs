use merapi_model::{ClassId, Flags, Model};
use merapi_span::{Symbol, TextSize};

use crate::enter::Sources;
use crate::ir::*;

pub struct AssertionHolder {
    pub class: ClassId,
    pub users: Vec<ClassId>,
    pub probe: (TextSize, ClassId),
}

impl Sources {
    pub fn register_interface_assert(
        &self,
        model: &Model,
        top: usize,
        user: ClassId,
        pos: TextSize,
    ) {
        let mut holders = self.assertion_holders.lock();
        if let Some(h) = holders.get_mut(&top) {
            if !h.users.contains(&user) {
                h.users.push(user);
            }
            if pos < h.probe.0 {
                h.probe = (pos, user);
            }
            return;
        }
        let class = self.define_synthetic_class(model, top);
        holders.insert(
            top,
            AssertionHolder {
                class,
                users: vec![user],
                probe: (pos, user),
            },
        );
    }

    pub fn assertions_holder_unit(&self, model: &Model, top: usize) -> Option<ClassUnit> {
        let holders = self.assertion_holders.lock();
        let holder = holders.get(&top)?;
        let top_class = &self.classes()[top];
        let file = &self.files[top_class.file];
        Some(ClassUnit {
            class: holder.class,
            name: model.class_name(holder.class),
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
            uses_assert: true,
            assertions: None,
            preview: false,
            decl_pos: holder.probe.0,
            start_pos: holder.probe.0,
            file: file.file,
            source_file: file
                .path
                .file_name()
                .map(|n| Symbol::intern(&n.to_string_lossy()))
                .unwrap_or_else(|| Symbol::intern("Unknown.java")),
            signature: None,
            nest: Nest {
                outer: Some(top_class.id),
                host: Some(top_class.id),
                enclosing_method: Some((top_class.id, None)),
                ..Nest::default()
            },
            annotations: Default::default(),
            module: None,
            final_assigns: Vec::new(),
            init_return: None,
        })
    }

    pub fn assertions_users(&self, top: usize) -> Option<(ClassId, Vec<ClassId>, ClassId)> {
        let holders = self.assertion_holders.lock();
        let holder = holders.get(&top)?;
        Some((holder.class, holder.users.clone(), holder.probe.1))
    }
}

pub fn assertions_disabled(owner: ClassId) -> MemberRef {
    MemberRef {
        owner,
        name: Symbol::intern("$assertionsDisabled"),
        descriptor: Symbol::intern("Z"),
        owner_is_interface: false,
    }
}
