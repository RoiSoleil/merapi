use merapi_model::Model;
use merapi_span::TextSize;
use rustc_hash::FxHashMap;

use crate::ir::*;
use crate::walk::PartMut;

const IGNORED: [&str; 19] = [
    "id",
    "pos",
    "start",
    "end",
    "close_name",
    "close_start",
    "close_end",
    "before",
    "literal",
    "thrown",
    "param_types",
    "label_uses",
    "label_refs",
    "completes",
    "endpos_lost",
    "missing",
    "expression",
    "parens",
    "paren",
];

pub(crate) fn shape(method: &MethodUnit, model: &Model, names: bool) -> Option<String> {
    let mut body = method.body.clone()?;
    for s in &mut body.stmts {
        plain_stmt(s, model, !names);
    }
    let text = format!("{:?}", body.stmts);
    let mut shape = String::with_capacity(text.len());
    let mut ids: FxHashMap<(&str, u32), usize> = FxHashMap::default();
    let mut locals = Vec::new();
    for p in &method.params {
        ids.insert(("LocalId", p.0), ids.len());
        locals.push(*p);
    }
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        if c == b'"' || c == b'\'' {
            let end = quoted(bytes, i);
            shape.push_str(&text[i..end]);
            i = end;
            continue;
        }
        if !c.is_ascii_alphabetic() && c != b'_' {
            let end = i + text[i..].chars().next().map_or(1, char::len_utf8);
            shape.push_str(&text[i..end]);
            i = end;
            continue;
        }
        let end = i + bytes[i..]
            .iter()
            .position(|b| !b.is_ascii_alphanumeric() && *b != b'_')
            .unwrap_or(bytes.len() - i);
        let word = &text[i..end];
        if matches!((word, names), ("ForEachArray", false) | ("Bootstrap", true)) {
            return None;
        }
        if IGNORED.contains(&word) && text[end..].starts_with(": ") {
            i = value(bytes, end + 2);
            continue;
        }
        if matches!(word, "LocalId" | "TargetId") && text[end..].starts_with('(') {
            let close = end + text[end..].find(')')?;
            let id: u32 = text[end + 1..close].trim().parse().ok()?;
            let next = ids.len();
            let index = *ids.entry((word, id)).or_insert(next);
            if index == next && word == "LocalId" {
                locals.push(LocalId(id));
            }
            shape.push_str(&format!("{word}({index})"));
            i = close + 1;
            continue;
        }
        shape.push_str(word);
        i = end;
    }
    for id in locals {
        let var = method.locals.get(id.index())?;
        shape.push_str(&format!(";{:?} {}", var.ty.erasure(model), var.is_final));
        if method.params.contains(&id) {
            continue;
        }
        if names {
            shape.push_str(&format!(" {:?}", var.name));
        }
        for (anno, path, _) in &var.annos {
            shape.push_str(&format!(" {anno:?}{path:?}"));
        }
    }
    Some(shape)
}

fn quoted(bytes: &[u8], at: usize) -> usize {
    let quote = bytes[at];
    let mut i = at + 1;
    while i < bytes.len() && bytes[i] != quote {
        i += if bytes[i] == b'\\' { 2 } else { 1 };
    }
    (i + 1).min(bytes.len())
}

fn value(bytes: &[u8], at: usize) -> usize {
    let mut depth = 0usize;
    let mut i = at;
    while i < bytes.len() {
        match bytes[i] {
            b'"' | b'\'' => {
                i = quoted(bytes, i);
                continue;
            }
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' if depth == 0 => return i,
            b')' | b']' | b'}' => depth -= 1,
            b',' if depth == 0 => return i,
            _ => {}
        }
        i += 1;
    }
    i
}

fn plain_expr(e: &mut Expr, model: &Model, lowered: bool) {
    e.ty = e.ty.erasure(model);
    if e.constant.is_some() {
        e.kind = ExprKind::Const;
        return;
    }
    let at = e.pos;
    if let ExprKind::Field { receiver, .. }
    | ExprKind::Invoke {
        receiver: Some(receiver),
        ..
    } = &mut e.kind
        && matches!(receiver.kind, ExprKind::This)
        && receiver.pos != at
    {
        receiver.literal = true;
        receiver.constant = Some(Const::Int(1));
        return plain_args(e, model, lowered);
    }
    if lowered
        && let ExprKind::Conditional {
            cond,
            then,
            otherwise,
            ..
        } = &mut e.kind
        && let Some(taken) = lowered_bool(cond)
    {
        let kept = if taken { then } else { otherwise };
        let kept = std::mem::replace(&mut **kept, Expr::error(at));
        *e = kept;
        return plain_expr(e, model, lowered);
    }
    match &mut e.kind {
        ExprKind::Switch(sw) => plain_switch(sw, model, lowered),
        ExprKind::Indy(indy) => {
            let func = &mut indy.func;
            func.target = func.target.erasure(model);
            func.desc_ret = func.desc_ret.erasure(model);
            func.desc_params.clear();
            func.desc_thrown.clear();
            for a in &mut indy.args {
                plain_expr(a, model, lowered);
            }
        }
        ExprKind::Let { stmts, expr } => {
            for s in stmts {
                plain_stmt(s, model, lowered);
            }
            plain_expr(expr, model, lowered);
        }
        _ => e.for_each_child_mut(&mut |c| plain_expr(c, model, lowered)),
    }
}

fn plain_args(e: &mut Expr, model: &Model, lowered: bool) {
    if let ExprKind::Invoke { args, .. } = &mut e.kind {
        for a in args {
            plain_expr(a, model, lowered);
        }
    }
}

fn plain_switch(sw: &mut SwitchStmt, model: &Model, lowered: bool) {
    let zero = TextSize::from(0);
    plain_expr(&mut sw.selector, model, lowered);
    for c in &mut sw.cases {
        for (_, at) in &mut c.labels {
            *at = zero;
        }
        for (_, at) in &mut c.pats {
            *at = zero;
        }
        for e in c.label_exprs.iter_mut().chain(&mut c.guard) {
            plain_expr(e, model, lowered);
        }
        for s in &mut c.stmts {
            plain_stmt(s, model, lowered);
        }
    }
}

fn plain_stmt(s: &mut Stmt, model: &Model, lowered: bool) {
    match &mut s.kind {
        StmtKind::Switch(sw) => return plain_switch(sw, model, lowered),
        StmtKind::Try(t) => {
            for (_, at) in t.catches.iter_mut().flat_map(|c| &mut c.types) {
                *at = TextSize::from(0);
            }
            for (_, _, at) in t.catches.iter_mut().flat_map(|c| &mut c.annos).flatten() {
                *at = 0;
            }
        }
        _ => {}
    }
    for part in s.parts_mut() {
        match part {
            PartMut::Expr(e) => plain_expr(e, model, lowered),
            PartMut::Stmt(s) => plain_stmt(s, model, lowered),
        }
    }
}
