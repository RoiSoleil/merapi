mod common;

use merapi_classfile::write::{Mode, from_class};
use merapi_classfile::{ClassFile, ClassSignature, FieldType, MethodDescriptor, MethodSignature};

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

fn scaled(full: usize) -> usize {
    if std::env::var_os("CI").is_some() || std::env::var_os("MERAPI_FULL_FUZZ").is_some() {
        full
    } else {
        full / 5
    }
}

fn exercise(bytes: &[u8]) {
    let _ = common::walk(bytes);
    if let Ok(cf) = ClassFile::parse(bytes) {
        for mode in [Mode::Preserve, Mode::Rebuild { compute_maxs: true }] {
            if let Ok(mut b) = from_class(&cf, mode) {
                if let Ok(out) = b.to_bytes() {
                    let _ = common::walk(&out);
                }
            }
        }
    }
}

fn seeds() -> Vec<Vec<u8>> {
    let mut seeds = Vec::new();
    if let Some(corpus) = common::compile_corpus() {
        for (dir, _) in corpus.outputs.iter().take(2) {
            for f in common::class_files(dir) {
                seeds.push(std::fs::read(f).unwrap());
            }
        }
    }
    let mut b =
        merapi_classfile::write::ClassBuilder::new(52, 0x21, "a/B", Some("java/lang/Object"));
    let mut c = merapi_classfile::write::CodeBuilder::new();
    c.op(merapi_classfile::Opcode::Return);
    b.add_method(0x9, "m", "()V").set_code(c);
    seeds.push(b.to_bytes().unwrap());
    seeds
}

#[test]
fn random_bytes_never_panic() {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    for i in 0..scaled(20_000) {
        let len = rng.below(600);
        let mut data: Vec<u8> = (0..len).map(|_| rng.next() as u8).collect();
        if i % 2 == 0 && data.len() >= 10 {
            data[..4].copy_from_slice(&[0xCA, 0xFE, 0xBA, 0xBE]);
            data[8] = 0;
            data[9] = rng.below(8) as u8;
        }
        exercise(&data);
    }
}

#[test]
fn mutated_class_files_never_panic() {
    let seeds = seeds();
    let mut rng = Rng(0xD1B5_4A32_D192_ED03);
    for _ in 0..scaled(30_000) {
        let seed = &seeds[rng.below(seeds.len())];
        let mut data = seed.clone();
        match rng.below(4) {
            0 => {
                let n = rng.below(data.len());
                data.truncate(n);
            }
            1 => {
                for _ in 0..1 + rng.below(4) {
                    let at = rng.below(data.len());
                    data[at] = rng.next() as u8;
                }
            }
            2 => {
                let at = rng.below(data.len());
                let v = rng.next() as u8;
                data.insert(at, v);
            }
            _ => {
                let at = rng.below(data.len().saturating_sub(1));
                data[at] ^= 1 << rng.below(8);
                data[at + 1] = data[at + 1].wrapping_add(1);
            }
        }
        exercise(&data);
    }
}

#[test]
fn random_text_never_panics_in_signature_parsers() {
    let alphabet = b"LTI[;<>:+-*.()V^/JZaB";
    let mut rng = Rng(42);
    for _ in 0..scaled(100_000) {
        let len = rng.below(24);
        let s: String = (0..len)
            .map(|_| alphabet[rng.below(alphabet.len())] as char)
            .collect();
        let _ = ClassSignature::parse(&s);
        let _ = MethodSignature::parse(&s);
        let _ = MethodDescriptor::parse(&s);
        let _ = FieldType::parse(&s);
    }
}
