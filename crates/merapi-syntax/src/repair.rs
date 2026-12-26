use crate::SyntaxKind::{self, IDENT, WHITESPACE};
use crate::lexer::Lexed;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RepairPlace {
    After(u32),
    Over(u32, u32),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Repair {
    pub place: RepairPlace,
    pub kinds: Vec<SyntaxKind>,
}

type RawToken = (u32, SyntaxKind, SyntaxKind);

pub(crate) fn apply(lexed: &mut Lexed<'_>, repairs: &[Repair]) {
    let mut out: Vec<RawToken> = Vec::with_capacity(lexed.len() + repairs.len() * 2);
    let mut added = vec![false; repairs.len()];
    let mut at = 0;
    let mut i = 0;
    loop {
        for (repair, added) in repairs.iter().zip(&mut added) {
            if repair.place == RepairPlace::After(at) && !*added {
                *added = true;
                out.extend(repair.kinds.iter().map(|&kind| (at, kind, kind)));
            }
        }
        while i < lexed.len() && lexed.kind(i).is_trivia() {
            out.push(lexed.raw_tokens()[i]);
            i += 1;
        }
        if i >= lexed.len() {
            break;
        }
        let range = lexed.text_range(i);
        let (start, end) = (range.start as u32, range.end as u32);
        let covering = repairs.iter().find_map(|r| match r.place {
            RepairPlace::Over(from, to) if (at..=start).contains(&from) && to >= end => {
                Some((to, r))
            }
            _ => None,
        });
        let Some((to, repair)) = covering else {
            out.push(lexed.raw_tokens()[i]);
            i += 1;
            at = end;
            continue;
        };
        while i < lexed.len() && (lexed.text_start(i) as u32) < to {
            i += 1;
        }
        let end = lexed.text_start(i) as u32;
        let mut kinds = repair.kinds.iter();
        match kinds.next() {
            None => out.push((start, WHITESPACE, WHITESPACE)),
            Some(&IDENT) => {
                out.push((start, IDENT, IDENT));
                out.push((start, WHITESPACE, WHITESPACE));
            }
            Some(&kind) => out.push((start, kind, kind)),
        }
        out.extend(kinds.map(|&kind| (end, kind, kind)));
        at = to;
    }
    lexed.set_raw_tokens(out);
}
