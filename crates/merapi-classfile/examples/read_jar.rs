use std::io::Read;
use std::time::{Duration, Instant};

use merapi_classfile::write::{Mode, from_class};
use merapi_classfile::{Attribute, ClassFile};

fn load(path: &str) -> Vec<Vec<u8>> {
    let file = std::fs::File::open(path).expect("cannot open jar");
    let mut zip = zip::ZipArchive::new(file).expect("not a zip");
    let mut out = Vec::new();
    for i in 0..zip.len() {
        let mut e = zip.by_index(i).expect("bad entry");
        if e.name().ends_with(".class") {
            let mut b = Vec::with_capacity(e.size() as usize);
            e.read_to_end(&mut b).expect("cannot read entry");
            out.push(b);
        }
    }
    out
}

fn headers(classes: &[Vec<u8>]) -> usize {
    let mut n = 0;
    for c in classes {
        let cf = ClassFile::parse(c).expect("parse");
        for m in cf.fields.iter().chain(cf.methods.iter()) {
            n += m.name(&cf.constant_pool).expect("name").len();
            n += m.descriptor(&cf.constant_pool).expect("descriptor").len();
        }
    }
    n
}

fn full(classes: &[Vec<u8>]) -> usize {
    let mut n = 0;
    for c in classes {
        let cf = ClassFile::parse(c).expect("parse");
        let cp = &cf.constant_pool;
        for m in cf.fields.iter().chain(cf.methods.iter()) {
            for a in m.attributes.iter() {
                if let Attribute::Code(code) = a.decode(cp).expect("attribute") {
                    n += code.instructions().count();
                    for ca in code.attributes.iter() {
                        if let Attribute::StackMapTable(f) = ca.decode(cp).expect("code attribute")
                        {
                            n += f.iter().count();
                        }
                    }
                } else {
                    n += 1;
                }
            }
        }
        n += cf
            .attributes
            .iter()
            .filter(|a| a.decode(cp).is_ok())
            .count();
    }
    n
}

fn write(classes: &[Vec<u8>]) -> usize {
    let mut n = 0;
    for c in classes {
        let cf = ClassFile::parse(c).expect("parse");
        n += from_class(&cf, Mode::Preserve)
            .expect("convert")
            .to_bytes()
            .expect("write")
            .len();
    }
    n
}

fn convert(classes: &[Vec<u8>]) -> usize {
    let mut n = 0;
    for c in classes {
        let cf = ClassFile::parse(c).expect("parse");
        n += from_class(&cf, Mode::Preserve)
            .expect("convert")
            .methods
            .len();
    }
    n
}

fn best(classes: &[Vec<u8>], f: fn(&[Vec<u8>]) -> usize) -> (Duration, usize) {
    let mut best = Duration::MAX;
    let mut r = 0;
    for _ in 0..5 {
        let t = Instant::now();
        r = std::hint::black_box(f(classes));
        best = best.min(t.elapsed());
    }
    (best, r)
}

fn main() {
    for path in std::env::args().skip(1) {
        let classes = load(&path);
        let bytes: usize = classes.iter().map(Vec::len).sum();
        println!(
            "{path}: {} classes, {:.1} MB",
            classes.len(),
            bytes as f64 / 1e6
        );
        for (label, f) in [
            (
                "headers + member names/descriptors",
                headers as fn(&[Vec<u8>]) -> usize,
            ),
            ("full decode (attributes, code, frames)", full),
            ("reader to writer model (preserve)", convert),
            ("preserve-mode rewrite", write),
        ] {
            let (d, _) = best(&classes, f);
            println!(
                "  {label}: {:.2} ms ({:.0} MB/s, {:.2} us/class)",
                d.as_secs_f64() * 1e3,
                bytes as f64 / 1e6 / d.as_secs_f64(),
                d.as_secs_f64() * 1e6 / classes.len() as f64
            );
        }
    }
}
