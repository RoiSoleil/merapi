use std::hint::black_box;
use std::time::{Duration, Instant};

use merapi_jimage::Platform;
use merapi_model::{ClassId, Flags, MethodId, Model, ModelOptions, Type};
use merapi_testkit::jdk;
use merapi_types::{ArgType, Instantiation, Phase, Selection, Target, Types};

fn median(mut samples: Vec<Duration>) -> Duration {
    samples.sort();
    samples[samples.len() / 2]
}

fn micros(d: Duration) -> String {
    format!("{:.2} µs", d.as_secs_f64() * 1e6)
}

struct Bench<'a> {
    model: &'a Model,
    types: &'a Types<'a>,
}

impl Bench<'_> {
    fn class(&self, name: &str) -> ClassId {
        self.model.find(name).unwrap_or_else(|| panic!("{name}"))
    }

    fn candidates(&self, class: ClassId, name: &str) -> Vec<MethodId> {
        let mut out = Vec::new();
        for k in self.model.self_and_supertypes(class).unwrap() {
            let mut own = self.model.declared_methods(k, name).unwrap();
            own.reverse();
            for m in own {
                let f = self.model.method(m).unwrap().flags;
                if f.contains(Flags::SYNTHETIC) || f.contains(Flags::BRIDGE) {
                    continue;
                }
                if k != class && f.contains(Flags::STATIC) && self.types.is_interface(k) {
                    continue;
                }
                out.push(m);
            }
        }
        out
    }

    fn call<'d>(
        &self,
        site: &Type,
        name: &str,
        args: &[ArgType<'d>],
        target: Target,
    ) -> Instantiation<'d> {
        let class = site.class_id().unwrap();
        let cands = self.candidates(class, name);
        let res = self.types.resolve_method(site, &cands, args, None);
        let Selection::Found(m) = res.selection else {
            panic!("{name}: {:?}", res.selection);
        };
        self.types
            .check_method(site, m, args, None, res.phase, target)
            .unwrap_or_else(|e| panic!("{name}: {}", e.message(self.types)))
    }

    fn poly<'d>(&self, site: &Type, name: &str, args: &[ArgType<'d>]) -> ArgType<'d> {
        match self.call(site, name, args, Target::AnyPoly) {
            Instantiation::Partial(p) => ArgType::Call(p),
            Instantiation::Done(i) => ArgType::Standalone(i.method_type.ret),
        }
    }
}

fn time<F: FnMut()>(iterations: usize, mut f: F) -> (Duration, Duration) {
    let t0 = Instant::now();
    f();
    let first = t0.elapsed();
    let mut samples = Vec::with_capacity(iterations);
    for _ in 0..iterations {
        let t = Instant::now();
        f();
        samples.push(t.elapsed());
    }
    (first, median(samples))
}

fn main() {
    let Some(jdk) = jdk::latest() else {
        eprintln!("skipping: no JDK");
        return;
    };
    let model = Model::new(ModelOptions {
        platform: Some(Platform::current(&jdk.home).unwrap()),
        class_path: Vec::new(),
        ..Default::default()
    })
    .unwrap();
    let types = Types::new(&model);
    let b = Bench {
        model: &model,
        types: &types,
    };
    let string = Type::class(b.class("java/lang/String"));
    let integer = Type::class(b.class("java/lang/Integer"));
    let long = Type::class(b.class("java/lang/Long"));
    let stream = b.class("java/util/stream/Stream");
    let collectors = Type::class(b.class("java/util/stream/Collectors"));
    let function = b.class("java/util/function/Function");
    let map = b.class("java/util/Map");
    let list = b.class("java/util/List");
    let entry = b.class("java/util/Map$Entry");
    let comparator = b.class("java/util/Comparator");
    let stream_string = Type::parameterized(stream, vec![string.clone()], None);
    let fsi = Type::parameterized(function, vec![string.clone(), integer.clone()], None);
    let target_group = Type::parameterized(
        map,
        vec![
            integer.clone(),
            Type::parameterized(list, vec![string.clone()], None),
        ],
        None,
    );
    let target_count = Type::parameterized(map, vec![integer.clone(), long.clone()], None);
    let target_list = Type::parameterized(list, vec![integer.clone()], None);
    let target_cmp = Type::parameterized(
        comparator,
        vec![Type::parameterized(
            entry,
            vec![string.clone(), integer.clone()],
            None,
        )],
        None,
    );

    let group_by = || {
        let inner = b.poly(
            &collectors,
            "groupingBy",
            &[ArgType::Standalone(fsi.clone())],
        );
        black_box(b.call(
            &stream_string,
            "collect",
            &[inner],
            Target::Assign(&target_group),
        ));
    };
    let group_count = || {
        let counting = b.poly(&collectors, "counting", &[]);
        let inner = b.poly(
            &collectors,
            "groupingBy",
            &[ArgType::Standalone(fsi.clone()), counting],
        );
        black_box(b.call(
            &stream_string,
            "collect",
            &[inner],
            Target::Assign(&target_count),
        ));
    };
    let of_collect = || {
        let s = match b.call(
            &Type::class(stream),
            "of",
            &[ArgType::Standalone(integer.clone())],
            Target::None,
        ) {
            Instantiation::Done(i) => i.method_type.ret,
            Instantiation::Partial(_) => unreachable!(),
        };
        let inner = b.poly(&collectors, "toList", &[]);
        black_box(b.call(&s, "collect", &[inner], Target::Assign(&target_list)));
    };
    let by_key = || {
        black_box(b.call(
            &Type::class(entry),
            "comparingByKey",
            &[],
            Target::Assign(&target_cmp),
        ));
    };
    let inner_only = || {
        let counting = b.poly(&collectors, "counting", &[]);
        black_box(b.poly(
            &collectors,
            "groupingBy",
            &[ArgType::Standalone(fsi.clone()), counting],
        ));
    };
    let counting_only = || {
        black_box(b.poly(&collectors, "counting", &[]));
    };
    let resolve_only = || {
        let counting = b.poly(&collectors, "counting", &[]);
        let inner = b.poly(
            &collectors,
            "groupingBy",
            &[ArgType::Standalone(fsi.clone()), counting],
        );
        let cands = b.candidates(stream, "collect");
        black_box(types.resolve_method(&stream_string, &cands, &[inner], None));
    };
    let cands = || {
        black_box(b.candidates(stream, "collect"));
        black_box(b.candidates(b.class("java/util/stream/Collectors"), "groupingBy"));
        black_box(b.candidates(b.class("java/util/stream/Collectors"), "counting"));
    };
    let lub = || {
        black_box(types.lub(&[integer.clone(), string.clone()]));
    };
    let subtype = || {
        let al = Type::parameterized(b.class("java/util/ArrayList"), vec![string.clone()], None);
        let it = Type::parameterized(
            b.class("java/lang/Iterable"),
            vec![Type::Wildcard(std::sync::Arc::new(
                merapi_model::Wildcard::Extends(Type::class(b.class("java/lang/CharSequence"))),
            ))],
            None,
        );
        black_box(types.is_subtype(&al, &it));
    };
    let _ = Phase::Basic;
    let iterations = 2000;
    for (name, f) in [
        ("collect(groupingBy(f))", &group_by as &dyn Fn()),
        ("collect(groupingBy(f, counting()))", &group_count),
        ("Stream.of(x).collect(toList())", &of_collect),
        ("Map.Entry.comparingByKey()", &by_key),
        ("lub(Integer, String)", &lub),
        ("candidates", &cands),
        ("counting poly", &counting_only),
        ("groupingBy(f, counting()) poly", &inner_only),
        ("... + resolve collect", &resolve_only),
        (
            "ArrayList<String> <: Iterable<? extends CharSequence>",
            &subtype,
        ),
    ] {
        let (first, warm) = time(iterations, f);
        println!(
            "{name:55} first {:>12}  warm median {:>12}",
            micros(first),
            micros(warm)
        );
    }
}
