mod common;

use std::collections::BTreeMap;
use std::process::Command;

use merapi_model::{Flags, MethodId, Type};
use merapi_types::{
    ArgType, Instantiated, Instantiation, MethodCheckError, Phase, PolyInstantiation, Selection,
    Target,
};

use common::{Env, env};

#[derive(Clone)]
enum A {
    T(&'static str),
    C(Box<Call>),
}

#[derive(Clone)]
enum Site {
    New(&'static str),
    Static(&'static str),
    Expr(&'static str),
    Call(Box<Call>),
}

#[derive(Clone)]
struct Call {
    site: Site,
    name: &'static str,
    args: Vec<A>,
    targs: Option<Vec<&'static str>>,
}

fn st(class: &'static str, name: &'static str, args: Vec<A>) -> Call {
    Call {
        site: Site::Static(class),
        name,
        args,
        targs: None,
    }
}

fn on(site: &'static str, name: &'static str, args: Vec<A>) -> Call {
    Call {
        site: Site::Expr(site),
        name,
        args,
        targs: None,
    }
}

fn chain(site: Call, name: &'static str, args: Vec<A>) -> Call {
    Call {
        site: Site::Call(Box::new(site)),
        name,
        args,
        targs: None,
    }
}

fn c(call: Call) -> A {
    A::C(Box::new(call))
}

struct Case {
    java: &'static str,
    call: Call,
    target: Option<&'static str>,
}

fn case(java: &'static str, call: Call, target: Option<&'static str>) -> Case {
    Case { java, call, target }
}

const PARAMS: &str = "int i, long l, char ch, Integer bi, Long bl, String s, Object o, char[] ca, int[] ia, \
List<String> ls, List<Integer> li, List<Object> lo, ArrayList<String> als, Collection<Integer> ci, \
Stream<String> ss, Function<String,Integer> fsi, Map<String,Integer> msi, List<? extends Number> lwn, \
Comparator<String> cs, java.io.PrintStream ps, Set<Map.Entry<String,Integer>> es, List<List<String>> lls, \
Optional<String> os, Predicate<String> pred, Class<java.time.DayOfWeek> cdw, String[] sa, List raw, \
List<java.time.LocalDate> lld, java.time.DayOfWeek dw, BinaryOperator<String> bos, Supplier<Integer> supi";

fn cases() -> Vec<Case> {
    use A::T;
    vec![
        case(
            "List<Integer> x = Arrays.asList(i, i);",
            st("java.util.Arrays", "asList", vec![T("int"), T("int")]),
            Some("List<Integer>"),
        ),
        case(
            "var x = Arrays.asList(i, s);",
            st("java.util.Arrays", "asList", vec![T("int"), T("String")]),
            None,
        ),
        case(
            "List<Object> x = Arrays.asList(s, bi);",
            st(
                "java.util.Arrays",
                "asList",
                vec![T("String"), T("Integer")],
            ),
            Some("List<Object>"),
        ),
        case(
            "List<String> x = Collections.emptyList();",
            st("java.util.Collections", "emptyList", vec![]),
            Some("List<String>"),
        ),
        case(
            "var x = Collections.emptyList();",
            st("java.util.Collections", "emptyList", vec![]),
            None,
        ),
        case(
            "Integer x = Collections.max(ci);",
            st(
                "java.util.Collections",
                "max",
                vec![T("Collection<Integer>")],
            ),
            Some("Integer"),
        ),
        case(
            "int x = Collections.max(li);",
            st("java.util.Collections", "max", vec![T("List<Integer>")]),
            Some("int"),
        ),
        case(
            "Object x = Collections.max(lo);",
            st("java.util.Collections", "max", vec![T("List<Object>")]),
            Some("Object"),
        ),
        case(
            "List<String> x = Arrays.asList(bi);",
            st("java.util.Arrays", "asList", vec![T("Integer")]),
            Some("List<String>"),
        ),
        case(
            "List<String> x = ss.collect(Collectors.toList());",
            on(
                "Stream<String>",
                "collect",
                vec![c(st("java.util.stream.Collectors", "toList", vec![]))],
            ),
            Some("List<String>"),
        ),
        case(
            "Comparator<String> x = Comparator.comparing(fsi);",
            st(
                "java.util.Comparator",
                "comparing",
                vec![T("Function<String,Integer>")],
            ),
            Some("Comparator<String>"),
        ),
        case(
            "Map<String,Integer> x = Map.of(s, bi);",
            st("java.util.Map", "of", vec![T("String"), T("Integer")]),
            Some("Map<String,Integer>"),
        ),
        case(
            "Comparator<Map.Entry<String,Integer>> x = Map.Entry.comparingByKey();",
            st("java.util.Map.Entry", "comparingByKey", vec![]),
            Some("Comparator<Map.Entry<String,Integer>>"),
        ),
        case(
            "Map<Integer,List<String>> x = ss.collect(Collectors.groupingBy(fsi));",
            on(
                "Stream<String>",
                "collect",
                vec![c(st(
                    "java.util.stream.Collectors",
                    "groupingBy",
                    vec![T("Function<String,Integer>")],
                ))],
            ),
            Some("Map<Integer,List<String>>"),
        ),
        case(
            "Map<Integer,Long> x = ss.collect(Collectors.groupingBy(fsi, Collectors.counting()));",
            on(
                "Stream<String>",
                "collect",
                vec![c(st(
                    "java.util.stream.Collectors",
                    "groupingBy",
                    vec![
                        T("Function<String,Integer>"),
                        c(st("java.util.stream.Collectors", "counting", vec![])),
                    ],
                ))],
            ),
            Some("Map<Integer,Long>"),
        ),
        case(
            "Map<Boolean,List<String>> x = ss.collect(Collectors.partitioningBy(pred));",
            on(
                "Stream<String>",
                "collect",
                vec![c(st(
                    "java.util.stream.Collectors",
                    "partitioningBy",
                    vec![T("Predicate<String>")],
                ))],
            ),
            Some("Map<Boolean,List<String>>"),
        ),
        case(
            "String x = String.valueOf(ca);",
            st("java.lang.String", "valueOf", vec![T("char[]")]),
            Some("String"),
        ),
        case(
            "String x = String.valueOf(o);",
            st("java.lang.String", "valueOf", vec![T("Object")]),
            Some("String"),
        ),
        case(
            "String x = String.valueOf(bi);",
            st("java.lang.String", "valueOf", vec![T("Integer")]),
            Some("String"),
        ),
        case(
            "long x = Math.max(i, l);",
            st("java.lang.Math", "max", vec![T("int"), T("long")]),
            Some("long"),
        ),
        case(
            "int x = Math.max(i, bi);",
            st("java.lang.Math", "max", vec![T("int"), T("Integer")]),
            Some("int"),
        ),
        case(
            "boolean x = li.remove(bi);",
            on("List<Integer>", "remove", vec![T("Integer")]),
            Some("boolean"),
        ),
        case(
            "Integer x = li.remove(i);",
            on("List<Integer>", "remove", vec![T("int")]),
            Some("Integer"),
        ),
        case(
            "ps.println(ca);",
            on("java.io.PrintStream", "println", vec![T("char[]")]),
            None,
        ),
        case(
            "ps.println(ch);",
            on("java.io.PrintStream", "println", vec![T("char")]),
            None,
        ),
        case(
            "ps.println(bi);",
            on("java.io.PrintStream", "println", vec![T("Integer")]),
            None,
        ),
        case(
            "ps.println(null);",
            on("java.io.PrintStream", "println", vec![T("null")]),
            None,
        ),
        case(
            "Set<String> x = Collections.singleton(s);",
            st("java.util.Collections", "singleton", vec![T("String")]),
            Some("Set<String>"),
        ),
        case(
            "List<String> x = Collections.unmodifiableList(ls);",
            st(
                "java.util.Collections",
                "unmodifiableList",
                vec![T("List<String>")],
            ),
            Some("List<String>"),
        ),
        case(
            "List<? extends Number> x = Collections.unmodifiableList(lwn);",
            st(
                "java.util.Collections",
                "unmodifiableList",
                vec![T("List<? extends Number>")],
            ),
            Some("List<? extends Number>"),
        ),
        case(
            "Stream<Integer> x = Stream.of(bi, bi);",
            st(
                "java.util.stream.Stream",
                "of",
                vec![T("Integer"), T("Integer")],
            ),
            Some("Stream<Integer>"),
        ),
        case(
            "Stream<String> x = Stream.of(s);",
            st("java.util.stream.Stream", "of", vec![T("String")]),
            Some("Stream<String>"),
        ),
        case(
            "List<List<String>> x = Collections.singletonList(Collections.emptyList());",
            st(
                "java.util.Collections",
                "singletonList",
                vec![c(st("java.util.Collections", "emptyList", vec![]))],
            ),
            Some("List<List<String>>"),
        ),
        case(
            "Comparator<String> x = Collections.reverseOrder(cs);",
            st(
                "java.util.Collections",
                "reverseOrder",
                vec![T("Comparator<String>")],
            ),
            Some("Comparator<String>"),
        ),
        case(
            "Comparator<String> x = Comparator.naturalOrder();",
            st("java.util.Comparator", "naturalOrder", vec![]),
            Some("Comparator<String>"),
        ),
        case(
            "String x = Objects.requireNonNull(s);",
            st("java.util.Objects", "requireNonNull", vec![T("String")]),
            Some("String"),
        ),
        case(
            "List<Integer> x = Stream.of(bi).collect(Collectors.toList());",
            chain(
                st("java.util.stream.Stream", "of", vec![T("Integer")]),
                "collect",
                vec![c(st("java.util.stream.Collectors", "toList", vec![]))],
            ),
            Some("List<Integer>"),
        ),
        case(
            "String[] x = ls.toArray(sa);",
            on("List<String>", "toArray", vec![T("String[]")]),
            Some("String[]"),
        ),
        case(
            "List<String> x = ss.sorted(Comparator.reverseOrder()).toList();",
            chain(
                on(
                    "Stream<String>",
                    "sorted",
                    vec![c(st("java.util.Comparator", "reverseOrder", vec![]))],
                ),
                "toList",
                vec![],
            ),
            Some("List<String>"),
        ),
        case(
            "Function<String,String> x = Function.identity();",
            st("java.util.function.Function", "identity", vec![]),
            Some("Function<String,String>"),
        ),
        case(
            "UnaryOperator<String> x = UnaryOperator.identity();",
            st("java.util.function.UnaryOperator", "identity", vec![]),
            Some("UnaryOperator<String>"),
        ),
        case(
            "BinaryOperator<Integer> x = BinaryOperator.minBy(Comparator.naturalOrder());",
            st(
                "java.util.function.BinaryOperator",
                "minBy",
                vec![c(st("java.util.Comparator", "naturalOrder", vec![]))],
            ),
            Some("BinaryOperator<Integer>"),
        ),
        case(
            "Stream<Object> x = Stream.concat(ss, Stream.of(bi));",
            st(
                "java.util.stream.Stream",
                "concat",
                vec![
                    T("Stream<String>"),
                    c(st("java.util.stream.Stream", "of", vec![T("Integer")])),
                ],
            ),
            Some("Stream<Object>"),
        ),
        case(
            "Collections.sort(ls);",
            st("java.util.Collections", "sort", vec![T("List<String>")]),
            None,
        ),
        case(
            "EnumSet<java.time.DayOfWeek> x = EnumSet.noneOf(cdw);",
            st(
                "java.util.EnumSet",
                "noneOf",
                vec![T("Class<java.time.DayOfWeek>")],
            ),
            Some("EnumSet<java.time.DayOfWeek>"),
        ),
        case(
            "List<String> x = Collections.synchronizedList(als);",
            st(
                "java.util.Collections",
                "synchronizedList",
                vec![T("ArrayList<String>")],
            ),
            Some("List<String>"),
        ),
        case(
            "Optional<String> x = Optional.empty();",
            st("java.util.Optional", "empty", vec![]),
            Some("Optional<String>"),
        ),
        case(
            "Optional<Object> x = Optional.of(s);",
            st("java.util.Optional", "of", vec![T("String")]),
            Some("Optional<Object>"),
        ),
        case(
            "Stream<Map.Entry<String,Integer>> x = es.stream().sorted(Map.Entry.comparingByValue());",
            chain(
                on("Set<Map.Entry<String,Integer>>", "stream", vec![]),
                "sorted",
                vec![c(st("java.util.Map.Entry", "comparingByValue", vec![]))],
            ),
            Some("Stream<Map.Entry<String,Integer>>"),
        ),
        case(
            "Map<String,List<String>> x = ss.collect(Collectors.groupingBy(Function.identity()));",
            on(
                "Stream<String>",
                "collect",
                vec![c(st(
                    "java.util.stream.Collectors",
                    "groupingBy",
                    vec![c(st("java.util.function.Function", "identity", vec![]))],
                ))],
            ),
            Some("Map<String,List<String>>"),
        ),
        case(
            "List<CharSequence> x = Arrays.<CharSequence>asList(s, s);",
            Call {
                site: Site::Static("java.util.Arrays"),
                name: "asList",
                args: vec![T("String"), T("String")],
                targs: Some(vec!["CharSequence"]),
            },
            Some("List<CharSequence>"),
        ),
        case(
            "Object x = Collections.<Comparable>max(ci);",
            Call {
                site: Site::Static("java.util.Collections"),
                name: "max",
                args: vec![T("Collection<Integer>")],
                targs: Some(vec!["Comparable"]),
            },
            Some("Object"),
        ),
        case(
            "Set<Integer> x = new HashSet<>(Arrays.asList(bi, bi));",
            Call {
                site: Site::New("java.util.HashSet"),
                name: "<init>",
                args: vec![c(st(
                    "java.util.Arrays",
                    "asList",
                    vec![T("Integer"), T("Integer")],
                ))],
                targs: None,
            },
            Some("Set<Integer>"),
        ),
        case(
            "Map<String,List<Integer>> x = new HashMap<>();",
            Call {
                site: Site::New("java.util.HashMap"),
                name: "<init>",
                args: vec![],
                targs: None,
            },
            Some("Map<String,List<Integer>>"),
        ),
        case(
            "List<String> x = new ArrayList<>(ls);",
            Call {
                site: Site::New("java.util.ArrayList"),
                name: "<init>",
                args: vec![T("List<String>")],
                targs: None,
            },
            Some("List<String>"),
        ),
        case(
            "List<Number> x = Collections.unmodifiableList(li);",
            st(
                "java.util.Collections",
                "unmodifiableList",
                vec![T("List<Integer>")],
            ),
            Some("List<Number>"),
        ),
        case(
            "Integer x = Collections.max(li, cs);",
            st(
                "java.util.Collections",
                "max",
                vec![T("List<Integer>"), T("Comparator<String>")],
            ),
            Some("Integer"),
        ),
        case(
            "int x = Integer.compare(i, bi);",
            st("java.lang.Integer", "compare", vec![T("int"), T("Integer")]),
            Some("int"),
        ),
        case(
            "Object x = Objects.requireNonNullElse(s, bi);",
            st(
                "java.util.Objects",
                "requireNonNullElse",
                vec![T("String"), T("Integer")],
            ),
            Some("Object"),
        ),
        case(
            "Iterable<String> x = Collections.emptySet();",
            st("java.util.Collections", "emptySet", vec![]),
            Some("Iterable<String>"),
        ),
        case(
            "List<? super Integer> x = Collections.emptyList();",
            st("java.util.Collections", "emptyList", vec![]),
            Some("List<? super Integer>"),
        ),
        case(
            "Collection<List<String>> x = Collections.nCopies(i, ls);",
            st(
                "java.util.Collections",
                "nCopies",
                vec![T("int"), T("List<String>")],
            ),
            Some("Collection<List<String>>"),
        ),
        case(
            "List<String> x = Collections.unmodifiableList(raw);",
            st("java.util.Collections", "unmodifiableList", vec![T("List")]),
            Some("List<String>"),
        ),
        case(
            "Collections.sort(lld);",
            st(
                "java.util.Collections",
                "sort",
                vec![T("List<java.time.LocalDate>")],
            ),
            None,
        ),
        case(
            "java.time.LocalDate x = Collections.max(lld);",
            st(
                "java.util.Collections",
                "max",
                vec![T("List<java.time.LocalDate>")],
            ),
            Some("java.time.LocalDate"),
        ),
        case(
            "EnumSet<java.time.DayOfWeek> x = EnumSet.of(dw);",
            st("java.util.EnumSet", "of", vec![T("java.time.DayOfWeek")]),
            Some("EnumSet<java.time.DayOfWeek>"),
        ),
        case(
            "Stream<String> x = Stream.empty();",
            st("java.util.stream.Stream", "empty", vec![]),
            Some("Stream<String>"),
        ),
        case(
            "String x = String.join(s, ls);",
            st(
                "java.lang.String",
                "join",
                vec![T("String"), T("List<String>")],
            ),
            Some("String"),
        ),
        case(
            "String x = String.join(s, s, s);",
            st(
                "java.lang.String",
                "join",
                vec![T("String"), T("String"), T("String")],
            ),
            Some("String"),
        ),
        case(
            "List<String> x = List.of(s, s);",
            st("java.util.List", "of", vec![T("String"), T("String")]),
            Some("List<String>"),
        ),
        case(
            "var x = List.of(sa);",
            st("java.util.List", "of", vec![T("String[]")]),
            None,
        ),
        case(
            "boolean x = Collections.addAll(lo, s, bi);",
            st(
                "java.util.Collections",
                "addAll",
                vec![T("List<Object>"), T("String"), T("Integer")],
            ),
            Some("boolean"),
        ),
        case(
            "Comparator<Map.Entry<String,Integer>> x = Map.Entry.comparingByValue(Comparator.reverseOrder());",
            st(
                "java.util.Map.Entry",
                "comparingByValue",
                vec![c(st("java.util.Comparator", "reverseOrder", vec![]))],
            ),
            Some("Comparator<Map.Entry<String,Integer>>"),
        ),
        case(
            "Map<String,Integer> x = ss.collect(Collectors.toMap(Function.identity(), fsi));",
            on(
                "Stream<String>",
                "collect",
                vec![c(st(
                    "java.util.stream.Collectors",
                    "toMap",
                    vec![
                        c(st("java.util.function.Function", "identity", vec![])),
                        T("Function<String,Integer>"),
                    ],
                ))],
            ),
            Some("Map<String,Integer>"),
        ),
        case(
            "String x = ss.reduce(s, bos);",
            on(
                "Stream<String>",
                "reduce",
                vec![T("String"), T("BinaryOperator<String>")],
            ),
            Some("String"),
        ),
        case(
            "int x = Optional.ofNullable(bi).orElse(i);",
            chain(
                st("java.util.Optional", "ofNullable", vec![T("Integer")]),
                "orElse",
                vec![T("int")],
            ),
            Some("int"),
        ),
        case(
            "Integer x = Objects.requireNonNullElseGet(bi, supi);",
            st(
                "java.util.Objects",
                "requireNonNullElseGet",
                vec![T("Integer"), T("Supplier<Integer>")],
            ),
            Some("Integer"),
        ),
        case(
            "Object x = Collections.<Object>max(lo);",
            Call {
                site: Site::Static("java.util.Collections"),
                name: "max",
                args: vec![T("List<Object>")],
                targs: Some(vec!["Object"]),
            },
            Some("Object"),
        ),
        case(
            "String x = Collections.emptyList();",
            st("java.util.Collections", "emptyList", vec![]),
            Some("String"),
        ),
        case(
            "int x = Math.abs(s);",
            st("java.lang.Math", "abs", vec![T("String")]),
            Some("int"),
        ),
        case(
            "char[] x = Character.toChars(l);",
            st("java.lang.Character", "toChars", vec![T("long")]),
            Some("char[]"),
        ),
        case(
            "List<Integer> x = Arrays.asList(ia);",
            st("java.util.Arrays", "asList", vec![T("int[]")]),
            Some("List<Integer>"),
        ),
        case(
            "Set<Map.Entry<String,Integer>> x = msi.entrySet();",
            on("Map<String,Integer>", "entrySet", vec![]),
            Some("Set<Map.Entry<String,Integer>>"),
        ),
        case(
            "Iterator<? extends Number> x = lwn.iterator();",
            on("List<? extends Number>", "iterator", vec![]),
            Some("Iterator<? extends Number>"),
        ),
        case(
            "Number x = lwn.get(i);",
            on("List<? extends Number>", "get", vec![T("int")]),
            Some("Number"),
        ),
    ]
}

fn sym_string(e: &Env, m: MethodId) -> String {
    let info = e.model.method(m).unwrap();
    let mut out = String::new();
    let mut tparams: Vec<Type> = Vec::new();
    if info.is_constructor() {
        tparams.extend(
            e.types
                .own_type_params(m.class)
                .iter()
                .map(|&v| Type::TypeVar(v)),
        );
    }
    tparams.extend(info.type_params.iter().map(|&v| Type::TypeVar(v)));
    if !tparams.is_empty() {
        out.push('<');
        out.push_str(&e.types.display_list(&tparams));
        out.push('>');
    }
    if info.is_constructor() {
        out.push_str(&e.show(&Type::class(m.class)));
    } else {
        out.push_str(info.name.as_str());
    }
    out.push('(');
    let n = info.params.len();
    for (k, p) in info.params.iter().enumerate() {
        if k > 0 {
            out.push(',');
        }
        if k + 1 == n
            && info.flags.contains(Flags::VARARGS)
            && let Type::Array(el) = p
        {
            out.push_str(&e.show(el));
            out.push_str("...");
            continue;
        }
        out.push_str(&e.show(p));
    }
    out.push(')');
    out
}

struct Outcome {
    chosen: Result<(MethodId, Phase), String>,
    inst: Result<Instantiated, MethodCheckError>,
    nested: Vec<(String, Instantiated)>,
}

fn site_type(e: &Env, site: &Site) -> Type {
    match site {
        Site::Static(c) | Site::New(c) => Type::class(e.class(c)),
        Site::Expr(t) => e.ty(t),
        Site::Call(call) => {
            let o = run(e, call, Target::None);
            match o.inst {
                Ok(i) => i.method_type.ret,
                Err(err) => panic!("receiver failed: {}", err.message(&e.types)),
            }
        }
    }
}

fn arg_types(e: &Env, args: &[A]) -> Vec<ArgType<'static>> {
    args.iter()
        .map(|a| match a {
            A::T(t) => ArgType::Standalone(e.ty(t)),
            A::C(call) => {
                let site = site_type(e, &call.site);
                let class = site.class_id().unwrap();
                let cands = e.candidates_of(class, call.name);
                let args = arg_types(e, &call.args);
                let targs: Option<Vec<Type>> = call
                    .targs
                    .as_ref()
                    .map(|v| v.iter().map(|t| e.ty(t)).collect());
                let res = e
                    .types
                    .resolve_method(&site, &cands, &args, targs.as_deref());
                let Selection::Found(m) = res.selection else {
                    panic!("nested {} not resolved: {:?}", call.name, res.selection);
                };
                match e.types.check_method(
                    &site,
                    m,
                    &args,
                    targs.as_deref(),
                    res.phase,
                    Target::AnyPoly,
                ) {
                    Ok(Instantiation::Partial(p)) => ArgType::Call(p),
                    Ok(Instantiation::Done(i)) => ArgType::Standalone(i.method_type.ret),
                    Err(err) => panic!("nested {} failed: {}", call.name, err.message(&e.types)),
                }
            }
        })
        .collect()
}

fn run(e: &Env, call: &Call, target: Target) -> Outcome {
    if let Site::New(class) = &call.site {
        let class = e.class(class);
        let ctors = e.model.declared_methods(class, "<init>").unwrap();
        let args = arg_types(e, &call.args);
        let res = e.types.resolve_diamond(class, None, &ctors, &args);
        let chosen = match &res.selection {
            Selection::Found(m) => Ok((*m, res.phase)),
            other => Err(format!("{other:?}")),
        };
        let inst = match &chosen {
            Ok((m, phase)) => match e
                .types
                .check_diamond(class, None, *m, &args, *phase, target)
            {
                Ok(Instantiation::Done(i)) => Ok(*i),
                Ok(Instantiation::Partial(_)) => panic!("unexpected partial"),
                Err(err) => Err(err),
            },
            Err(_) => Err(MethodCheckError::ArityMismatch { infer_vars: None }),
        };
        let mut nested = Vec::new();
        if let Ok(i) = &inst {
            collect_nested(&call.args, &i.poly_args, &mut nested);
        }
        return Outcome {
            chosen,
            inst,
            nested,
        };
    }
    let site = site_type(e, &call.site);
    let class = site.class_id().unwrap();
    let cands = e.candidates_of(class, call.name);
    let args = arg_types(e, &call.args);
    let targs: Option<Vec<Type>> = call
        .targs
        .as_ref()
        .map(|v| v.iter().map(|t| e.ty(t)).collect());
    let res = e
        .types
        .resolve_method(&site, &cands, &args, targs.as_deref());
    let chosen = match &res.selection {
        Selection::Found(m) => Ok((*m, res.phase)),
        Selection::Ambiguous(ms) => Err(format!(
            "ambiguous: {}",
            ms.iter()
                .map(|m| sym_string(e, *m))
                .collect::<Vec<_>>()
                .join(" / ")
        )),
        Selection::Inapplicable(ms) => {
            let mut msgs = Vec::new();
            for c in res
                .candidates
                .iter()
                .filter(|c| c.phase == res.phase && ms.contains(&c.method))
            {
                if let merapi_types::CandidateOutcome::Inapplicable(err) = &c.outcome {
                    msgs.push(raw_error(e, err));
                }
            }
            Err(format!("inapplicable: {}", msgs.join(" | ")))
        }
        Selection::NotFound => Err("not found".into()),
    };
    let inst = match &chosen {
        Ok((m, phase)) => {
            match e
                .types
                .check_method(&site, *m, &args, targs.as_deref(), *phase, target)
            {
                Ok(Instantiation::Done(i)) => Ok(*i),
                Ok(Instantiation::Partial(_)) => panic!("unexpected partial"),
                Err(err) => Err(err),
            }
        }
        Err(_) => Err(MethodCheckError::ArityMismatch { infer_vars: None }),
    };
    let mut nested = Vec::new();
    if let Ok(i) = &inst {
        collect_nested(&call.args, &i.poly_args, &mut nested);
    }
    Outcome {
        chosen,
        inst,
        nested,
    }
}

fn collect_nested(
    args: &[A],
    polys: &[Option<PolyInstantiation>],
    out: &mut Vec<(String, Instantiated)>,
) {
    for (a, p) in args.iter().zip(polys) {
        if let (A::C(call), Some(p)) = (a, p) {
            out.push((call.name.to_string(), (*p.instantiated).clone()));
            collect_nested(&call.args, &p.instantiated.poly_args, out);
        }
    }
}

fn raw_error(e: &Env, err: &MethodCheckError) -> String {
    use merapi_types::{InferenceError as IE, MethodCheckDetail as D};
    let list = |ts: &[Type]| e.types.display_list(ts);
    let infer = |ie: &IE| -> String {
        let frag = |k: &merapi_types::BoundKind, ts: &[Type]| {
            let key = match k {
                merapi_types::BoundKind::Eq => "eq.bounds",
                merapi_types::BoundKind::Lower => "lower.bounds",
                merapi_types::BoundKind::Upper => "upper.bounds",
            };
            format!("(compiler.misc.{key}: {})", list(ts))
        };
        match ie {
            IE::IncompatibleEqBounds { var, bounds }
            | IE::IncompatibleUpperBounds { var, bounds } => {
                format!("({}: {}, {})", ie.key(), e.show(var), list(bounds))
            }
            IE::IncompatibleBounds { var, first, second } => format!(
                "({}: {}, {}, {})",
                ie.key(),
                e.show(var),
                frag(&first.0, &first.1),
                frag(&second.0, &second.1)
            ),
            IE::InferredDoNotConform {
                inferred, bounds, ..
            } => {
                format!("({}: {}, {})", ie.key(), e.show(inferred), list(bounds))
            }
            IE::NoConformingInstance { vars, from, to } => {
                format!(
                    "({}: {}, {}, {})",
                    ie.key(),
                    list(vars),
                    e.show(from),
                    e.show(to)
                )
            }
            other => format!("({})", other.key()),
        }
    };
    let detail = |d: &D| match d {
        D::InconvertibleTypes { found, req } => format!(
            "(compiler.misc.inconvertible.types: {}, {})",
            e.show(found),
            e.show(req)
        ),
        D::PossibleLossOfPrecision { found, req } => format!(
            "(compiler.misc.possible.loss.of.precision: {}, {})",
            e.show(found),
            e.show(req)
        ),
        D::Inference(ie) => infer(ie),
        D::Other(s) => s.clone(),
        D::Functional { message, .. } => message.clone(),
    };
    match err {
        MethodCheckError::ArityMismatch { infer_vars: None } => format!("({})", err.key()),
        MethodCheckError::ArityMismatch {
            infer_vars: Some(v),
        } => format!("({}: {})", err.key(), list(v)),
        MethodCheckError::ArgMismatch {
            infer_vars: None,
            detail: d,
            ..
        }
        | MethodCheckError::VarargsMismatch {
            infer_vars: None,
            detail: d,
        } => format!("({}: {})", err.key(), detail(d)),
        MethodCheckError::ArgMismatch {
            infer_vars: Some(v),
            detail: d,
            ..
        }
        | MethodCheckError::VarargsMismatch {
            infer_vars: Some(v),
            detail: d,
        } => {
            format!("({}: {}, {})", err.key(), list(v), detail(d))
        }
        MethodCheckError::Inference(ie) => infer(ie),
        MethodCheckError::ExplicitParamDoNotConform { arg, bounds } => {
            format!("({}: {}, {})", err.key(), e.show(arg), list(bounds))
        }
        other => format!("({})", other.key()),
    }
}

fn ambiguous_order(err: &str, mine: &str) -> bool {
    let parts: Vec<&str> = mine
        .trim_start_matches("ambiguous: ")
        .split(" / ")
        .collect();
    match (
        parts.first().and_then(|p| err.find(p)),
        parts.get(1).and_then(|p| err.rfind(p)),
    ) {
        (Some(a), Some(b)) => a < b,
        _ => false,
    }
}

fn normalize(s: &str) -> String {
    let mut s = s.to_string();
    while let Some(p) = s.find("compiler.misc.type.captureof: ") {
        let rest = &s[p + "compiler.misc.type.captureof: ".len()..];
        let digits = rest.chars().take_while(|c| c.is_ascii_digit()).count();
        let after = &rest[digits..];
        let after = after.strip_prefix(", ").unwrap_or(after);
        s = format!("{}capture# of {}", &s[..p], after);
    }
    let mut out = String::new();
    let mut chars = s.chars().peekable();
    while let Some(ch) = chars.next() {
        out.push(ch);
        if out.ends_with("capture#") {
            while chars.peek().is_some_and(|c| c.is_ascii_digit()) {
                chars.next();
            }
        }
    }
    out
}

fn sig_string(e: &Env, i: &Instantiated) -> String {
    normalize(&format!(
        "({}){}",
        e.types.display_list(&i.inferred.params),
        e.show(&i.inferred.ret)
    ))
}

#[derive(Default, Debug)]
struct JavacLine {
    resolutions: Vec<(String, String, String)>,
    insts: Vec<(usize, String, String)>,
    errors: Vec<String>,
}

fn split_top(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut cur = String::new();
    for ch in s.chars() {
        match ch {
            '(' | '<' | '{' => depth += 1,
            ')' | '>' | '}' => depth -= 1,
            _ => {}
        }
        if ch == ',' && depth == 0 && cur.ends_with(|c: char| c != ' ') {
            out.push(std::mem::take(&mut cur));
            continue;
        }
        cur.push(ch);
    }
    out.push(cur);
    out.into_iter().map(|x| x.trim().to_string()).collect()
}

fn javac_oracle(e: &Env, cases: &[Case]) -> Option<BTreeMap<usize, JavacLine>> {
    let dir = tempfile::tempdir().unwrap();
    let mut src = String::from(
        "import java.util.*;\nimport java.util.function.*;\nimport java.util.stream.*;\nclass O {\n",
    );
    let first_line = 5;
    for (k, c) in cases.iter().enumerate() {
        src.push_str(&format!("  void m{k}({PARAMS}) {{ {} }}\n", c.java));
    }
    src.push_str("}\n");
    let file = dir.path().join("O.java");
    std::fs::write(&file, &src).unwrap();
    let out = Command::new(e.jdk.javac())
        .arg("-XDdebug.verboseResolution=all")
        .arg("-XDrawDiagnostics")
        .arg("-Xmaxerrs")
        .arg("1000")
        .arg("-d")
        .arg(dir.path())
        .arg(&file)
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stderr).to_string();
    let mut lines: BTreeMap<usize, JavacLine> = BTreeMap::new();
    for l in text.lines() {
        let Some(rest) = l.strip_prefix("O.java:") else {
            continue;
        };
        let mut it = rest.splitn(3, ':');
        let line: usize = it.next()?.parse().ok()?;
        let col: usize = it.next()?.parse().ok()?;
        let msg = it.next()?.trim().to_string();
        if line < first_line {
            continue;
        }
        let idx = line - first_line;
        let entry = lines.entry(idx).or_default();
        if let Some(body) = msg.strip_prefix("compiler.note.deferred.method.inst: ") {
            let parts = split_top(body);
            entry
                .insts
                .push((col, parts[0].clone(), normalize(&parts[1])));
        } else if let Some(body) = msg
            .strip_prefix("compiler.note.verbose.resolve.multi: ")
            .or_else(|| msg.strip_prefix("compiler.note.verbose.resolve.multi.1: "))
        {
            let parts = split_top(body);
            let name = parts[0].clone();
            let chosen: i64 = parts[2].parse().unwrap_or(-1);
            let phase = parts[3].clone();
            let cands = &body[body.find(",{").map(|p| p + 1).unwrap_or(0)..];
            let marker = format!("applicable.method.found: {chosen}, ");
            let marker1 = format!("applicable.method.found.1: {chosen}, ");
            let sig = cands
                .find(&marker)
                .map(|p| p + marker.len())
                .or_else(|| cands.find(&marker1).map(|p| p + marker1.len()))
                .map(|p| {
                    let s = &cands[p..];
                    let mut depth = 0;
                    let mut end = s.len();
                    for (bi, ch) in s.char_indices() {
                        match ch {
                            '(' => depth += 1,
                            ')' => {
                                depth -= 1;
                                if depth == 0 {
                                    end = bi + 1;
                                    break;
                                }
                            }
                            _ => {}
                        }
                    }
                    s[..end].to_string()
                })
                .unwrap_or_default();
            if chosen >= 0 {
                entry.resolutions.push((name, phase, sig));
            }
        } else if msg.starts_with("compiler.err") {
            entry.errors.push(normalize(&msg));
        }
    }
    Some(lines)
}

#[test]
fn inference_matches_javac() {
    let Some(e) = env() else { return };
    let cases = cases();
    let Some(oracle) = javac_oracle(e, &cases) else {
        panic!("javac oracle failed to run");
    };
    let mut failures = Vec::new();
    let mut checked = 0;
    for (k, c) in cases.iter().enumerate() {
        let jl = oracle.get(&k);
        let target_ty = c.target.map(|t| e.ty(t));
        let target = match &target_ty {
            Some(t) => Target::Assign(t),
            None => Target::None,
        };
        let o = run(e, &c.call, target);
        let empty = JavacLine::default();
        let jl = jl.unwrap_or(&empty);
        if !jl.errors.is_empty() {
            let mine = match (&o.chosen, &o.inst) {
                (Err(msg), _) => msg.clone(),
                (Ok(_), Err(err)) => raw_error(e, err),
                (Ok(_), Ok(i)) => format!("success {}", sig_string(e, i)),
            };
            let matched = jl.errors.iter().any(|err| {
                let core = mine
                    .trim_start_matches("inapplicable: ")
                    .split(" | ")
                    .all(|part| err.contains(part.trim()));
                (mine.starts_with("ambiguous")
                    && err.contains("compiler.err.ref.ambiguous")
                    && ambiguous_order(err, &mine))
                    || (!mine.starts_with("success") && !mine.starts_with("ambiguous") && core)
            });
            eprintln!(
                "[{k}] error case\n  javac: {:?}\n  mine:  {mine}",
                jl.errors
            );
            if !matched {
                failures.push(format!(
                    "[{k}] {}\n  javac: {:?}\n  mine:  {mine}",
                    c.java, jl.errors
                ));
            }
            checked += 1;
            continue;
        }
        let (m, phase) = match &o.chosen {
            Ok(x) => *x,
            Err(msg) => {
                failures.push(format!("[{k}] {}\n  javac: ok\n  mine:  {msg}", c.java));
                continue;
            }
        };
        let jres: Vec<&(String, String, String)> = jl
            .resolutions
            .iter()
            .filter(|r| r.0 == c.call.name)
            .collect();
        let phase_name = match phase {
            Phase::Basic => "BASIC",
            Phase::Box => "BOX",
            Phase::Varargs => "VARARITY",
        };
        let my_sym = sym_string(e, m);
        if !jres.iter().any(|r| r.1 == phase_name && r.2 == my_sym) {
            failures.push(format!(
                "[{k}] {}\n  javac resolutions: {:?}\n  mine: {my_sym} in {phase_name}",
                c.java, jres
            ));
        }
        let inst = match &o.inst {
            Ok(i) => i,
            Err(err) => {
                failures.push(format!(
                    "[{k}] {}\n  javac: ok\n  mine:  {}",
                    c.java,
                    raw_error(e, err)
                ));
                continue;
            }
        };
        let mut mine: Vec<(String, String)> = Vec::new();
        if e.model
            .method(m)
            .is_some_and(|i| !i.type_params.is_empty() || i.is_constructor())
        {
            mine.push((my_sym.clone(), sig_string(e, inst)));
        }
        for (_, n) in &o.nested {
            if let Some(nm) = n.method
                && e.model
                    .method(nm)
                    .is_some_and(|i| !i.type_params.is_empty())
            {
                mine.push((sym_string(e, nm), sig_string(e, n)));
            }
        }
        let mut theirs: Vec<(String, String)> = jl
            .insts
            .iter()
            .map(|(_, a, b)| (a.clone(), b.clone()))
            .collect();
        if matches!(c.call.site, Site::Call(_)) {
            let mut receiver = Vec::new();
            if let Site::Call(rc) = &c.call.site {
                let ro = run(e, rc, Target::None);
                if let (Ok((rm, _)), Ok(ri)) = (&ro.chosen, &ro.inst)
                    && e.model
                        .method(*rm)
                        .is_some_and(|i| !i.type_params.is_empty())
                {
                    receiver.push((sym_string(e, *rm), sig_string(e, ri)));
                }
                for (_, n) in &ro.nested {
                    if let Some(nm) = n.method
                        && e.model
                            .method(nm)
                            .is_some_and(|i| !i.type_params.is_empty())
                    {
                        receiver.push((sym_string(e, nm), sig_string(e, n)));
                    }
                }
            }
            mine.extend(receiver);
        }
        mine.sort();
        theirs.sort();
        if !theirs.iter().all(|t| mine.contains(t)) {
            failures.push(format!(
                "[{k}] {}\n  javac: {:?}\n  mine:  {:?}",
                c.java, theirs, mine
            ));
        }
        checked += 1;
    }
    eprintln!("checked {checked}/{} cases against javac", cases.len());
    assert!(
        failures.is_empty(),
        "{} mismatches:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
