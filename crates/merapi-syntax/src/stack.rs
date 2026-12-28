pub const MAX_DEPTH: usize = 1 << 17;
pub(crate) const MAX_CLASS_DEPTH: u32 = 1000;
pub const MAX_LINKS: usize = if cfg!(debug_assertions) {
    10_000
} else {
    30_000
};
pub const LINKS_AT_ONCE: usize = 256;
pub const WORKER: usize = 512 * 1024 * 1024;
pub const RED_ZONE: usize = if cfg!(debug_assertions) || cfg!(not(target_arch = "x86_64")) {
    256 * 1024
} else {
    128 * 1024
};
pub const STACK_SEGMENT: usize = 8 * 1024 * 1024;

const COMFORTABLE: usize = if cfg!(debug_assertions) {
    112 * 1024
} else if cfg!(target_arch = "x86_64") {
    16 * 1024
} else {
    20 * 1024
};
const TIGHT: usize = if cfg!(debug_assertions) {
    84 * 1024
} else if cfg!(target_arch = "x86_64") {
    12_800
} else {
    16 * 1024
};
const MARGIN: usize = 64 * 1024 * 1024;
const FRAMES: usize = 512 * 1024;

pub fn sizes(load: usize) -> [usize; 2] {
    [COMFORTABLE, TIGHT].map(|level| load.saturating_mul(level).saturating_add(MARGIN))
}

pub const SHALLOW: usize = MARGIN / 2 / TIGHT;

pub(crate) fn halves(kind: crate::SyntaxKind) -> usize {
    if kind == crate::SyntaxKind::BINARY_EXPR {
        1
    } else {
        2
    }
}

pub fn has_room_for(node: &crate::SyntaxNode, ecj: bool) -> bool {
    let Some(left) = stacker::remaining_stack() else {
        return true;
    };
    let fits = |load: usize| load.saturating_mul(TIGHT).saturating_add(FRAMES) <= left;
    let length: usize = node.text_range().len().into();
    fits(length + length / 4) || fits(load(node, ecj))
}

fn load(node: &crate::SyntaxNode, ecj: bool) -> usize {
    let (mut path, mut longest) = (0, 0);
    for event in node.preorder() {
        match event {
            rowan::WalkEvent::Enter(n) => {
                path += if ecj { 2 } else { halves(n.kind()) };
                longest = longest.max(path);
            }
            rowan::WalkEvent::Leave(n) => path -= if ecj { 2 } else { halves(n.kind()) },
        }
    }
    let load = longest / 2 + 1;
    if ecj { load + load / 4 } else { load }
}
