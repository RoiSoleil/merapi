use std::path::Path;
use std::process::Command;

use merapi_testkit::jdk::{self, Jdk};

const OUTER: &str = r#"package p;

import ANNOTATIONS.*;

public class Outer {
    public class Inner {
        public Inner(@NonNull String s, @Nullable String t) {}
    }

    public class Gen<T> {
        public Gen(@NonNull String s, T t) {}
    }

    public static class Nested {
        public Nested(@Nullable String s, @NonNull String t) {}
    }

    public enum E {
        A("a", null);

        E(@NonNull String s, @Nullable String t) {}

        public static void use(@Nullable String s, @NonNull String t) {}
    }
}
"#;

const CLIENT: &str = r#"import p.Outer;

public class C {
    void f(Outer o) {
        o.new Inner(null, null);
        o.new Gen<String>(null, null);
        new Outer.Nested(null, null);
        Outer.E.use(null, null);
    }
}
"#;

const RETURNS: &str = r#"import java.util.function.Supplier;
import org.eclipse.jdt.annotation.*;

public class R {
    interface S { @NonNull String get(); }

    Supplier<String> field = () -> { return null; };

    @NonNull String lambda() {
        Supplier<String> s = () -> { return null; };
        S t = () -> { return null; };
        S u = () -> null;
        Supplier<String> v = () -> null;
        return "";
    }

    @Nullable String afterAnonymous() {
        Object o = new Object() {
            @NonNull String inner() { return "x"; }
        };
        return null;
    }

    @NonNull String afterLocalClass() {
        class L {
            @Nullable String inner() { return null; }
        }
        return null;
    }
}
"#;

const EXPRESSION_LAMBDAS: &str = r#"import java.util.List;
import org.eclipse.jdt.annotation.*;

public class X {
    interface S { @NonNull String get(); }
    interface L { List<@NonNull String> get(); }
    interface V { void run(); }

    static String legacy() { return ""; }

    void m(List<@Nullable String> nullables, boolean b) {
        L l = () -> nullables;
        L l2 = () -> { return nullables; };
        S s = () -> legacy();
        S c = () -> b ? null : "";
        S c2 = () -> { return b ? null : ""; };
        V v = () -> legacy();
    }
}
"#;

const CONTRADICTIONS: &str = r#"import java.util.*;
import org.eclipse.jdt.annotation.*;

class Box<@Nullable T> {
    Box(T t) {}
    T get() { return null; }
    void put(T t) {}
    <@NonNull V> V gen(V v, T t) { return v; }
}

interface Fn<@NonNull T> { T apply(T t); }

interface Two<T, N extends Number> {
    void m(@NonNull N a);
    void m(@Nullable T b);
}

interface Pair<A, B extends Collection<A>, D extends List<A>> {
    void m(B b);
    void m(D d);
}

interface Mixed extends Pair<Integer, ArrayList<@NonNull Integer>, ArrayList<@Nullable Integer>> {}

interface Num extends Two<Integer, Integer> {}

public class C {
    Fn<@Nullable String> field = t -> t;
    Fn<? extends @Nullable String> wild = t -> t;
    Num num = x -> { x = null; };
    Mixed mixed = x -> { x.add(null); };

    void members(Box<@NonNull String> b) {
        b.get();
        b.put("x");
        new Box<@NonNull String>("x");
        b.gen(1, "a");
        b.<@NonNull Integer>gen(1, "a");
    }

    Fn<@Nullable String> ret() { return t -> t; }

    <U> U infer(Fn<U> f) { throw new RuntimeException(); }

    void call() { @Nullable String s = infer(t -> t); }
}
"#;

const CAPTURED_NULLS: &str = r#"import java.util.*;
import org.eclipse.jdt.annotation.*;
class A {}
public class P {
  void m(List<?> l0, List<? extends @Nullable A> l1, List<? super @NonNull A> l2, List<? super @Nullable A> l3, List<? extends A> l4, List<@Nullable ? extends A> l5, List<@NonNull ?> l6) {
    l0.add(null); l1.add(null); l2.add(null); l3.add(null); l4.add(null); l5.add(null); l6.add(null);
  }
  <T extends @Nullable A> T a1() { return null; }
  <T extends @NonNull A> T a2() { return null; }
  <T extends List<@Nullable A>> T a3() { return null; }
  <T extends A & @Nullable Comparable<T>> T a4() { return null; }
  <T extends A> T a5() { return null; }
}
"#;

const INFERRED_POLY_ARGUMENTS: &str = r#"import java.util.*;
import java.util.function.*;
import org.eclipse.jdt.annotation.*;

class S2<@Nullable T> { S2(T t) {} }
class Box<T> { Box(T t) {} }

public class I {
    static <T> @NonNull T req(@Nullable T obj) { if (obj == null) throw new NullPointerException(); return obj; }
    static <T> List<T> of(T t) { return new ArrayList<>(); }
    static <T, U> U apply(T t, Function<T, U> f) { return f.apply(t); }
    static <U> U get(Supplier<U> s) { return s.get(); }
    static @NonNull Integer nn(String s) { return 1; }
    static @Nullable Integer nl(String s) { return null; }
    @Nullable String inst() { return null; }

    void m(@Nullable String ns) {
        @NonNull List<@Nullable String> a = req(of("1"));
        @NonNull List<@Nullable String> b = req(new ArrayList<>());
        S2<@NonNull String> c = new S2<>("x");
        Box<@NonNull String> d = new Box<>(ns);
        var e = new Box<>(ns);
        Box<@NonNull String> f = e;
        @NonNull Integer g = apply("x", s -> nn(s));
        @NonNull Integer h = apply("x", s -> nl(s));
        @NonNull Integer i = apply("x", I::nl);
        @NonNull String j = get(this::inst);
    }
}
"#;

const VARARGS_TARGETS: &str = r#"import java.util.*;
import org.eclipse.jdt.annotation.*;
@NonNullByDefault
public class V {
  static Object[] join(@Nullable Object... xs) { return new Object[0]; }
  static <T> T id(T t) { return t; }
  static void take(@NonNull String... xs) {}
  void m(String s, @Nullable String ns) {
    Object[] r = join(id(s));
    Object[] q = join(id(ns), s);
    take(id(ns));
    take("a", ns);
  }
}
"#;

const WILDCARD_NAMES: &str = r#"import java.util.*;
import java.util.function.*;
import org.eclipse.jdt.annotation.*;
class Box<@Nullable T> { void set(T t) {} T get() { return null; } }
interface Fn<@NonNull T> { T apply(T t); }
public class W {
  static void many(Fn<@Nullable String>... fs) {}
  static void one(int x, Fn<@Nullable String> f) {}
  void m(String @NonNull [] a, List<? super List<String>> l, List<? extends Map.Entry<String,String>> l2, List<? super String[]> l3) {
    new Box<String @NonNull []>().set(a);
    many(t -> t, t -> t);
    one(1, t -> t);
    l.add(null);
    l2.add(null);
    l3.add(null);
  }
}
"#;

const METHOD_REFERENCE_DESCRIPTORS: &str = r#"import java.util.*;
import java.util.function.*;
import org.eclipse.jdt.annotation.*;
interface FI<T> { T @NonNull[] getArray(T[] orig); }
interface FJ<T> { @NonNull T @NonNull[] getArray(T @NonNull[] orig); }
interface Sup<T> { @NonNull T get(); }
interface Mk { @NonNull Object make(@Nullable String s); }
public class M {
  static Object myWalk(Object p, @NonNull String... opts) { return p; }
  static void f(int i) {}
  static @Nullable String nul() { return null; }
  static String leg() { return ""; }
  static @NonNull String nn(@NonNull String s) { return s; }
  String inst(@Nullable String s) { return ""; }
  M(@NonNull String s) {}
  static void consumer(FI<String> f) {}
  static void consumer2(FJ<String> f) {}
  void m() {
    BiFunction<Object, @Nullable String, Object> m1 = M::myWalk;
    BiFunction<Object, @Nullable String[], Object> m2 = M::myWalk;
    BiFunction<Object, String[], Object> m3 = M::myWalk;
    Consumer<@Nullable Integer> c1 = M::f;
    Consumer<Integer> c2 = M::f;
    Sup<String> s1 = M::nul;
    Sup<String> s2 = M::leg;
    Function<@Nullable String, String> f1 = M::nn;
    Function<String, String> f2 = M::nn;
    BiFunction<@Nullable M, String, String> f3 = M::inst;
    Function<@Nullable String, M> f4 = M::new;
    consumer(String[]::clone);
    consumer2(String[]::clone);
    Supplier<@NonNull M> s3 = () -> new M("");
    Function<String, @NonNull String> f5 = this::inst;
  }
}
"#;

const METHOD_REFERENCE_SHAPES: &str = r#"import java.util.*;
import java.util.function.*;
import org.eclipse.jdt.annotation.*;
interface Fv { void m(Foo f, String @Nullable [] xs); }
interface Fi { void m(int[] a); }
interface Fo { void m(@NonNull Foo f, int[] a); }
class Foo {
  void m(String @NonNull ... xs) {}
  static void o(Object... xs) {}
  void p(Object... xs) {}
}
public class V {
  void t(List<? extends @NonNull String> l) {
    IntFunction<@NonNull String> f = l::get;
    Fv v = Foo::m;
    Fi i = Foo::o;
    Fo o = Foo::p;
  }
  <E extends List<String>> void w() { Function<@Nullable E, Object> h = E::size; }
}
"#;

const BARE_ARRAY_INITIALIZERS: &str = r#"import static org.eclipse.jdt.annotation.DefaultLocation.ARRAY_CONTENTS;
import org.eclipse.jdt.annotation.*;
@NonNullByDefault({ ARRAY_CONTENTS })
public class A {
	public Integer[] x1 = { 1, 2, 3, null };
	public Integer[][] x5 = { { 1, null }, null };
	void m() {
		Integer[] l1 = { 1, null };
		l1 = new Integer[] { null };
	}
	public Integer[] x3 = new Integer[] { 1, 2, 3, null };
}
"#;

const METHOD_REFERENCE_RECEIVERS: &str = r#"import java.util.*;
import java.util.function.*;
import org.eclipse.jdt.annotation.*;
class Box<T> {
  void m(T... xs) {}
  T get(Object... o) { throw new RuntimeException(); }
}
interface A1 { void f(@NonNull String s); }
interface A2 { void f(@Nullable String s); }
interface AB extends A1, A2 {}
class Gen { static <U> void take(Function<U, Integer> f, U u) {} }
public class Q {
  static void acc(String s) {}
  static void accn(@NonNull String s) {}
  void t(Box<@NonNull String> b, @NonNull String[] arr, List<@NonNull String> l) {
    Consumer<@NonNull String[]> c = b::m;
    Gen.take(String::length, "x");
    AB ab = Q::accn;
    Supplier<@NonNull Object> nl = l::getFirst;
  }
}
"#;

const BOUND_METHOD_REFERENCES: &str = r#"import java.util.function.*;
import org.eclipse.jdt.annotation.*;
class Box<T> {
  T get(Object... o) { throw new RuntimeException(); }
  @Nullable T maybe() { return null; }
}
public class S {
  void t(Box<@NonNull String> b, @NonNull String[] arr, Box<String> raw) {
    Function<Object, @NonNull String> f = b::get;
    Supplier<@NonNull String[]> s = arr::clone;
    Supplier<@NonNull String> m = b::maybe;
    Supplier<@NonNull String> r = raw::get;
  }
}
"#;

const METHOD_REFERENCES_EVERYWHERE: &str = r#"import java.util.function.*;
import org.eclipse.jdt.annotation.*;
public class P {
  static @Nullable String nul() { return null; }
  Supplier<@NonNull String> r(boolean b) {
    if (b) return b ? P::nul : () -> "";
    return P::nul;
  }
  void x(boolean b, int k) {
    Supplier<@NonNull String> s = b ? P::nul : P::nul;
    Object o = (Supplier<@NonNull String>) P::nul;
    if (false) { Supplier<@NonNull String> d = P::nul; }
    Supplier<@NonNull String> w = switch (k) { case 1 -> P::nul; default -> { yield P::nul; } };
    s = (b ? P::nul : (P::nul));
    while (true) { }
  }
  Supplier<@NonNull String> y() {
    throw new RuntimeException();
  }
  void z(Supplier<@NonNull String> s) {
    return;
  }
  void dead() {
    if (true) return;
    Supplier<@NonNull String> d = P::nul;
    z(P::nul);
    Supplier<@NonNull String> e;
    e = P::nul;
  }
}
"#;

const METHOD_REFERENCES_TO_OBJECT_AND_ARRAYS: &str = r#"import java.util.*;
import java.util.function.*;
import org.eclipse.jdt.annotation.*;
class Foo {
  String m() { return ""; }
  class Inner { Inner(@NonNull String s) {} }
  static class SInner<T> { SInner(T t) {} }
}
class Sup { @Nullable String sm() { return null; } String lm() { return ""; } }
interface ArrFn { String @NonNull[] f(@NonNull String @NonNull[] a); }
interface ArrFn2 { Object[] f(String[] a); }
interface ArrFn3 { Object @NonNull[] f(String[] a); }
public class W extends Sup {
  @Nullable String sm() { return null; }
  void t(Foo foo, List raw, @NonNull String @NonNull[] arr) {
    Supplier<@NonNull Class<?>> s1 = foo::getClass;
    Function<Foo, @NonNull Class<?>> s2 = Foo::getClass;
    Supplier<@NonNull String> s3 = foo::toString;
    ToIntFunction<Foo> s4 = Foo::hashCode;
    BiPredicate<Foo, Object> s5 = Foo::equals;
    Function<@NonNull Foo, @NonNull String> s6 = Foo::toString;
    ArrFn a1 = String[]::clone;
    ArrFn2 a2 = Object[]::clone;
    ArrFn3 a3 = Object[]::clone;
    Supplier<String @NonNull[]> a4 = arr::clone;
    Supplier<@NonNull Object> r1 = raw::size;
    Function<List, @NonNull Object> r2 = List::isEmpty;


    Function<@Nullable String, Foo.SInner<String>> i3 = Foo.SInner::new;
    Supplier<@NonNull String> sp1 = super::sm;
    Supplier<@NonNull String> sp2 = super::lm;
    Supplier<@NonNull String> th1 = this::sm;
  }
  <E extends @NonNull List<String>> void v() { Function<E, Object> h = E::size; }
  <E extends List<String>> void v2() { Function<E, Object> h = E::size; }
}
"#;

const METHOD_REFERENCES_TO_VARIABLES_AND_INNER_CLASSES: &str = r#"import java.util.*;
import java.util.function.*;
import org.eclipse.jdt.annotation.*;
interface ArrN { @NonNull String @NonNull[] f(@NonNull String @NonNull[] a); }
interface Dflt { default @Nullable String d() { return null; } String e(); }
class Outer {
  class Inner { Inner(@NonNull String s) {} Inner() {} }
  void in() {
    Function<@Nullable String, Inner> f = Inner::new;
    Supplier<@NonNull Inner> g = Inner::new;
    Runnable r = new Runnable() { public void run() { Supplier<@NonNull String> s = this::toString; } };
  }
}
public class W2 {
  <T extends Object> void tv(T t, @NonNull T nt) {
    Supplier<@NonNull String> s2 = nt::toString;
    Function<T, @NonNull String> f = T::toString;
  }
  void d(Dflt x) {
    Supplier<@NonNull String> s = x::d;
    Function<Dflt, @NonNull String> f = Dflt::e;
    ArrN b = String[]::clone;
    Function<Object @NonNull[], Object> c = Object[]::clone;
  }
}
"#;

const INNER_CLASS_CONSTRUCTOR_ARGUMENTS: &str = r#"import org.eclipse.jdt.annotation.*;
public class Outer {
	interface Foo { @Nullable String get(); }
	class Bar { Bar(@NonNull String s, String... rest) {} }
	static <T> T id(T t) { return t; }
	Bar a(Foo foo) { return new Bar(id(foo.get())); }
	Bar b(Foo foo) { return new Bar(id(foo.get()), "x", "y"); }
	void c(@Nullable String x) {
		class Inner2 { class Deep { Deep(@NonNull String s) {} } }
		new Inner2().new Deep(id(x));
	}
}
"#;

const MEMBER_TYPE_RECEIVERS: &str = r#"import java.util.*;
import java.util.function.*;
import org.eclipse.jdt.annotation.*;
public class M {
	void m() {
		Function<Map.Entry<String, String>, String> f = Map.Entry::getKey;
		Function<Map.Entry, Object> g = Map.Entry::getValue;
		Function<List<String>, Object> h = List::size;
		Function<Object, String> i = Object::toString;
	}
	<E extends List<String>> void v() { Function<E, Object> h = E::size; }
}
"#;

const INHERITED_MEMBERS_THROUGH_SUPER: &str = r#"import java.util.*;
import org.eclipse.jdt.annotation.*;
class Sup<S> { S pick() { return null; } @Nullable S f; S g; }
public class Y<Q> extends Sup<@NonNull Q> {
	@NonNull Q a() { return super.pick(); }
	@NonNull Q b() { return super.g; }
	@NonNull Q c() { return super.f; }
	@NonNull Q d() { return Y.super.g; }
	class In extends Sup<@Nullable String> {
		@NonNull String e() { return super.g; }
		@NonNull Q h() { return Y.super.g; }
		@NonNull Q i() { return Y.this.g; }
	}
	Object o = new Sup<@Nullable String>() { @NonNull String k() { return super.g; } };
}
"#;

const REDEFINED_TYPE_VARIABLE_BOUNDS: &str = r#"import java.util.*;
import org.eclipse.jdt.annotation.*;
class Super<S> {
	<T extends List<S>> void pick(T list) {}
	<T extends List<@NonNull String>> void c(T t) {}
	<T extends Number & Comparable<@NonNull T>> void d(T t) {}
	<@NonNull T> void e(T t) {}
	<T> void g(List<T> t) {}
}
public class R extends Super<@NonNull String> {
	@Override <T extends List<@Nullable String>> void pick(T list) {}
	@Override <T extends List<String>> void c(T t) {}
	@Override <T extends Number & Comparable<@Nullable T>> void d(T t) {}
	@Override <@Nullable T> void e(T t) {}
	@Override <T extends @NonNull Object> void g(List<T> t) {}
}
class Q extends Super<String> {
	@Override <T extends List<@Nullable String>> void pick(T list) {}
}
"#;

const INFERRED_TYPE_VARIABLE_ARGUMENTS: &str = r#"import java.util.*;
import org.eclipse.jdt.annotation.*;
public class I<C extends List<@Nullable String>> {
	static <T extends List<@NonNull String>> void nn(T t) {}
	static <T extends @NonNull Object> void nobj(T t) {}
	static <T extends @Nullable Object> void nlobj(T t) {}
	static <T> void any(T t) {}
	static <T extends Comparable<T>> void cmp(T t) {}
	static <@NonNull T> void decl(T t) {}
	<U extends List<@Nullable String>> void a(U u, C c) { nn(u); nn(c); }
	<U extends List<@NonNull String>> void b(U u) { nn(u); any(u); }
	<U extends List<String>> void c(U u) { nn(u); }
	<U> void d(U u, @NonNull U nu) { nobj(u); nobj(nu); nlobj(u); any(u); decl(u); decl(nu); }
	<U extends @NonNull Object> void e(U u) { nobj(u); decl(u); }
	<U extends Comparable<U>> void g(U u) { cmp(u); }
	<U extends List<@Nullable String>> void i(U u) { I.<U>nn(u); }
}
"#;

const ENCLOSING_TYPE_ARGUMENTS: &str = r#"import org.eclipse.jdt.annotation.*;
class A<X> {
    public abstract class I<Y> {
        public abstract X foo(Y l);
        public X idX(X in) { return in; }
        public Y idY(Y in) { return in; }
        X fx;
    }
}
public class N extends A<@NonNull Object> {
    public class J extends I<@Nullable String> {
        @Override
        public @NonNull Object foo(@Nullable String l) {
            System.out.print(idX(null));
            System.out.print(this.idX(null));
            Object o = super.idX(null);
            @NonNull Object f = fx;
            return idY(null);
        }
        class K {
            void k() { J.this.idX(null); idX(null); }
        }
    }
}
"#;

const SWITCH_EXPRESSION_ARGUMENTS: &str = r#"import org.eclipse.jdt.annotation.*;
import java.util.function.*;
interface IN0 {}
interface IN1 extends IN0 {}
interface IN2 extends IN0 {}
public class SwitchArgs {
	@NonNull IN1 n1() { return new IN1() {}; }
	IN2 n2() { return null; }
	<M> void m(@NonNull Supplier<@NonNull M> m2) { }
	void testSw(int i) {
		m(this::n2); m(() -> n2()); m(switch(i) {
			case 1 -> this::n1;
			case 2 -> () -> n1();
			case 3 -> null;
			case 4 -> () -> n2();
			default -> this::n2; });
	}
}
"#;

const NESTED_POLY_INFERRED_BOUNDS: &str = r#"import java.util.*;
import org.eclipse.jdt.annotation.*;
public class P1 {
	static <T extends List<@NonNull String>> T nn(T t) { return t; }
	static <R> void take(R r) {}
	<U extends List<@Nullable String>> void a(U u) { take(nn(u)); }
	<U extends List<@Nullable String>> void b(U u) { Object o = nn(u); }
	<U extends List<@Nullable String>> void c(U u, boolean f) { take(f ? nn(u) : nn(u)); }
	<U extends List<@Nullable String>> void d(U u, int i) { take(switch(i) { case 1 -> nn(u); default -> nn(u); }); }
}
"#;

const RAW_SUPER_TYPE_VARIABLE_CONSTRAINTS: &str = r#"import java.util.*;
import org.eclipse.jdt.annotation.*;
class RawSuper<S> {
	<T extends List<@NonNull String>> void c(T t) {}
}
public class P2 extends RawSuper {
	@Override <T extends List<@Nullable String>> void c(T t) {}
}
"#;

const CHAINED_TYPE_VARIABLE_BOUNDS: &str = r#"import java.util.*;
import org.eclipse.jdt.annotation.*;
public class P3 {
	static <T extends List<@NonNull String>> T nn(T t) { return t; }
	<V extends List<@Nullable String>, U extends V> void m(U u) { Object o = nn(u); }
}
"#;

fn write(root: &Path, path: &str, text: &str) {
    let file = root.join(path);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, text).unwrap();
}

fn write_annotations(root: &Path, dir: &str, package: &str, target: &str) -> Vec<String> {
    let folder = package.replace('.', "/");
    ["NonNull", "Nullable"]
        .iter()
        .map(|name| {
            let path = format!("{dir}/{folder}/{name}.java");
            let text = format!(
                "package {package};\n\nimport java.lang.annotation.*;\n\n\
                 @Retention(RetentionPolicy.CLASS)\n@Target({target})\n\
                 public @interface {name} {{}}\n"
            );
            write(root, &path, &text);
            path
        })
        .collect()
}

fn ecj_problems(jdk: &Jdk, dir: &Path, args: &[&str]) -> Vec<String> {
    let output = Command::new(env!("CARGO_BIN_EXE_merapi"))
        .current_dir(dir)
        .env("JAVA_HOME", &jdk.home)
        .args([
            "--mode=ecj",
            "-21",
            "-proc:none",
            "-d",
            "none",
            "-warn:-unused",
        ])
        .args(args)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    stderr
        .lines()
        .chain(stdout.lines())
        .filter(|l| {
            !l.starts_with("----") && !l.contains(".java (at line") && !l.contains("problem")
        })
        .map(str::to_string)
        .collect()
}

fn type_use_problems(jdk: &Jdk, name: &str, source: &str) -> Vec<String> {
    type_use_problems_with(jdk, name, source, "-warn:+nullAnnot")
}

fn type_use_problems_with(jdk: &Jdk, name: &str, source: &str, warn: &str) -> Vec<String> {
    let work = tempfile::tempdir().unwrap();
    let mut args = vec![warn.to_string(), "-cp".into(), "src".into()];
    let nnbd = "src/org/eclipse/jdt/annotation/NonNullByDefault.java";
    write(
        work.path(),
        nnbd,
        "package org.eclipse.jdt.annotation;\n\npublic @interface NonNullByDefault {\n    \
         DefaultLocation[] value() default { DefaultLocation.PARAMETER, \
         DefaultLocation.RETURN_TYPE, DefaultLocation.FIELD, DefaultLocation.TYPE_BOUND, \
         DefaultLocation.TYPE_ARGUMENT };\n}\n",
    );
    let location = "src/org/eclipse/jdt/annotation/DefaultLocation.java";
    write(
        work.path(),
        location,
        "package org.eclipse.jdt.annotation;\n\npublic enum DefaultLocation {\n    \
         PARAMETER, RETURN_TYPE, FIELD, TYPE_PARAMETER, TYPE_BOUND, TYPE_ARGUMENT, \
         ARRAY_CONTENTS\n}\n",
    );
    args.push(nnbd.into());
    args.push(location.into());
    args.extend(write_annotations(
        work.path(),
        "src",
        "org.eclipse.jdt.annotation",
        "ElementType.TYPE_USE",
    ));
    let path = format!("src/{name}.java");
    write(work.path(), &path, source);
    args.push(path);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    ecj_problems(jdk, work.path(), &args)
}

#[test]
fn returns_are_checked_against_their_own_lambda_or_method() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    assert_eq!(
        type_use_problems(&jdk, "R", RETURNS),
        [
            "\tS t = () -> { return null; };",
            "\t                     ^^^^",
            "Null type mismatch: required '@NonNull String' but the provided value is null",
            "\tS u = () -> null;",
            "\t            ^^^^",
            "Null type mismatch: required '@NonNull String' but the provided value is null",
            "\treturn null;",
            "\t       ^^^^",
            "Null type mismatch: required '@NonNull String' but the provided value is null",
        ]
    );
}

#[test]
fn expression_lambdas_check_only_the_descriptor_nullness() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    assert_eq!(
        type_use_problems(&jdk, "X", EXPRESSION_LAMBDAS),
        [
            "\tL l2 = () -> { return nullables; };",
            "\t                      ^^^^^^^^^",
            "Null type mismatch (type annotations): required 'List<@NonNull String>' but this expression has type 'List<@Nullable String>'",
            "\tS s = () -> legacy();",
            "\t            ^^^^^^^^",
            "Null type safety (type annotations): The expression of type 'String' needs unchecked conversion to conform to '@NonNull String'",
            "\tS c = () -> b ? null : \"\";",
            "\t            ^^^^^^^^^^^^^",
            "Null type mismatch: required '@NonNull String' but the provided value is inferred as @Nullable",
            "\tS c2 = () -> { return b ? null : \"\"; };",
            "\t                          ^^^^",
            "Null type mismatch: required '@NonNull String' but the provided value is null",
        ]
    );
}

#[test]
fn javac_compiled_type_annotations_skip_synthetic_constructor_parameters() {
    javac_compiled_constructor_parameters(
        "org.eclipse.jdt.annotation",
        "ElementType.TYPE_USE",
        "-warn:+nullAnnot",
    );
}

#[test]
fn javac_compiled_declaration_annotations_skip_synthetic_constructor_parameters() {
    javac_compiled_constructor_parameters(
        "org.foo",
        "{ElementType.METHOD, ElementType.PARAMETER}",
        "-warn:+nullAnnot(org.foo.Nullable|org.foo.NonNull|org.foo.NonNullByDefault)",
    );
}

fn javac_compiled_constructor_parameters(package: &str, target: &str, option: &str) {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let mut sources = write_annotations(work.path(), "lib", package, target);
    write(
        work.path(),
        "lib/p/Outer.java",
        &OUTER.replace("ANNOTATIONS", package),
    );
    sources.push("lib/p/Outer.java".into());
    write(work.path(), "src/C.java", CLIENT);
    let status = Command::new(jdk.javac())
        .current_dir(work.path())
        .args(["-d", "lib-out"])
        .args(&sources)
        .status()
        .unwrap();
    assert!(status.success());
    assert_eq!(
        ecj_problems(&jdk, work.path(), &[option, "-cp", "lib-out", "src/C.java"]),
        [
            "\to.new Inner(null, null);",
            "\t            ^^^^",
            "Null type mismatch: required '@NonNull String' but the provided value is null",
            "\to.new Gen<String>(null, null);",
            "\t                  ^^^^",
            "Null type mismatch: required '@NonNull String' but the provided value is null",
            "\tnew Outer.Nested(null, null);",
            "\t                       ^^^^",
            "Null type mismatch: required '@NonNull String' but the provided value is null",
            "\tOuter.E.use(null, null);",
            "\t                  ^^^^",
            "Null type mismatch: required '@NonNull String' but the provided value is null",
        ]
    );
}

const F_BOUNDED: &str = r#"import org.eclipse.jdt.annotation.*;

public class Q<R extends Q<R, ?>, T> {
    @NonNull R root;

    Q(@Nullable R r) {
        root = r;
    }
}
"#;

#[test]
fn f_bounded_type_variables_render_their_bound_once() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    assert_eq!(
        type_use_problems(&jdk, "Q", F_BOUNDED),
        [
            "\troot = r;",
            "\t       ^",
            "Null type mismatch (type annotations): required '@NonNull R extends Q<R extends Q<R,?>,?>' but this expression has type '@Nullable R extends Q<R extends Q<R,?>,?>'",
        ]
    );
}

const TYPE_ARGUMENT_BOUNDS: &str = r#"import org.eclipse.jdt.annotation.*;

public class B {
    static class N<@NonNull T> {}
    static class L<@Nullable T> {}
    static class C<T extends @NonNull Number> {}

    N<@Nullable String> a;
    L<String> b;
    C<@Nullable ? extends Integer> c;
    C<? super @Nullable Integer> d;
    N<@NonNull String> ok;

    static <@Nullable U> void g() {}

    void m() {
        Object o = new L<@NonNull Integer>();
        B.<@NonNull String>g();
    }
}
"#;

#[test]
fn type_arguments_are_checked_against_null_constraints() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    assert_eq!(
        type_use_problems(&jdk, "B", TYPE_ARGUMENT_BOUNDS),
        [
            "\tN<@Nullable String> a;",
            "\t  ^^^^^^^^^^^^^^^^",
            "Null constraint mismatch: The type '@Nullable String' is not a valid substitute for the type parameter '@NonNull T'",
            "\tL<String> b;",
            "\t  ^^^^^^",
            "Null constraint mismatch: The type 'String' is not a valid substitute for the type parameter '@Nullable T'",
            "\tC<@Nullable ? extends Integer> c;",
            "\t  ^^^^^^^^^^^^^^^^^^^^^^^^^^^",
            "Null constraint mismatch: The type '@Nullable ? extends Integer' is not a valid substitute for the type parameter 'T extends @NonNull Number'",
            "\tC<? super @Nullable Integer> d;",
            "\t  ^^^^^^^^^^^^^^^^^^^^^^^^^",
            "Null constraint mismatch: The type '? super @Nullable Integer' is not a valid substitute for the type parameter 'T extends @NonNull Number'",
            "\tObject o = new L<@NonNull Integer>();",
            "\t                 ^^^^^^^^^^^^^^^^",
            "Null constraint mismatch: The type '@NonNull Integer' is not a valid substitute for the type parameter '@Nullable T'",
            "\tB.<@NonNull String>g();",
            "\t   ^^^^^^^^^^^^^^^",
            "Null constraint mismatch: The type '@NonNull String' is not a valid substitute for the type parameter '@Nullable U'",
        ]
    );
}

const OVERRIDE_CONTRACTS: &str = r#"import org.eclipse.jdt.annotation.*;
import java.util.List;

abstract class A<T> {
    abstract @NonNull T get(@Nullable String s, @NonNull Object o, List<@NonNull String> l);
}

abstract class B extends A<Integer> {
    @Nullable Integer get(String s, Object o, List<String> l) {
        return null;
    }
}
"#;

#[test]
fn overriding_methods_keep_the_inherited_null_contract() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    assert_eq!(
        type_use_problems(&jdk, "B", OVERRIDE_CONTRACTS),
        [
            "\t@Nullable Integer get(String s, Object o, List<String> l) {",
            "\t^^^^^^^^^^^^^^^^^",
            "The return type is incompatible with '@NonNull Integer' returned from A<Integer>.get(String, Object, List<String>) (mismatching null constraints)",
            "\t@Nullable Integer get(String s, Object o, List<String> l) {",
            "\t                      ^^^^^^",
            "Missing nullable annotation: inherited method from A<Integer> specifies this parameter as @Nullable",
            "\t@Nullable Integer get(String s, Object o, List<String> l) {",
            "\t                                ^^^^^^",
            "Missing non-null annotation: inherited method from A<Integer> specifies this parameter as @NonNull",
            "\t@Nullable Integer get(String s, Object o, List<String> l) {",
            "\t                                          ^^^^",
            "Illegal redefinition of parameter l, inherited method from A<Integer> declares this parameter as 'List<@NonNull String>' (mismatching null constraints)",
        ]
    );
}

const INHERITED_IMPLEMENTATIONS: &str = r#"import org.eclipse.jdt.annotation.*;
class A {
	public boolean m1(Object obj) { return this == obj; }
	public @Nullable String m2() { return null; }
	public void m3(String s) {}
}
interface I {
	public boolean m1(@Nullable Object obj);
	public @NonNull String m2();
	public void m3(@NonNull String s);
}
public class Y {
	I f() {
		class Z extends A implements I { }
		return new Z();
	}
}
"#;

#[test]
fn inherited_implementations_keep_the_interface_null_contract() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    assert_eq!(
        type_use_problems(&jdk, "Y", INHERITED_IMPLEMENTATIONS),
        [
            "\tclass Z extends A implements I { }",
            "\t                ^",
            "Parameter 1 of method m3(String) lacks a @NonNull annotation as specified in type I",
            "\tclass Z extends A implements I { }",
            "\t                ^",
            "The method @Nullable String m2() from A cannot implement the corresponding method from I due to incompatible nullness constraints",
            "\tclass Z extends A implements I { }",
            "\t                ^",
            "The method m1(Object) from A cannot implement the corresponding method from I due to incompatible nullness constraints",
        ]
    );
}

const INHERITED_NULL_ANNOTATIONS: &str = r#"import org.eclipse.jdt.annotation.*;

abstract class Super {
    public abstract @NonNull Object compatible(@Nullable Object arg);
}

interface I {
    @Nullable Object compatible(@NonNull Object arg);
    @Nullable String name(@Nullable Object o);
}

@NonNullByDefault
abstract class S extends Super implements I {
    public Object compatible(Object arg) {
        return this;
    }

    public String name(Object o) {
        return o.toString();
    }
}
"#;

#[test]
fn inherited_null_annotations_report_conflicts_like_ecj() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let compatible = "\tpublic Object compatible(Object arg) {";
    let name = "\tpublic String name(Object o) {";
    assert_eq!(
        type_use_problems_with(
            &jdk,
            "S",
            INHERITED_NULL_ANNOTATIONS,
            "-warn:+nullAnnot,+inheritNullAnnot"
        ),
        [
            compatible,
            "\t       ^^^^^^",
            "The default '@NonNull' conflicts with the inherited '@Nullable' annotation in the overridden method from I",
            compatible,
            "\t       ^^^^^^",
            "Conflict between inherited null annotations '@Nullable' declared in I versus '@NonNull' declared in Super ",
            compatible,
            "\t                         ^^^^^^",
            "Conflict between inherited null annotations '@NonNull' declared in I versus '@Nullable' declared in Super ",
            compatible,
            "\t                                ^^^",
            "The default '@NonNull' conflicts with the inherited '@Nullable' annotation in the overridden method from Super",
            name,
            "\t       ^^^^^^",
            "The default '@NonNull' conflicts with the inherited '@Nullable' annotation in the overridden method from I",
            name,
            "\t                          ^",
            "The default '@NonNull' conflicts with the inherited '@Nullable' annotation in the overridden method from I",
        ]
    );
}

const SEVERAL_TOP_LEVEL_CLASSES: &str = r#"import org.eclipse.jdt.annotation.*;
interface I<@Nullable T> { void m(T t); }
interface J<@Nullable T> { void m(T t); }
class V implements I<String> { public void m(@NonNull String t) {} }
class W<@Nullable U> implements J<U> { public void m(@NonNull U t) {} }
class X<@Nullable U> { void m(U u) {} }
class Y extends X<String> { void m(@NonNull String u) {} }
"#;

#[test]
fn null_constraints_are_reported_once_per_file_with_several_classes() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let (v, w, y) = (
        "\tclass V implements I<String> { public void m(@NonNull String t) {} }",
        "\tclass W<@Nullable U> implements J<U> { public void m(@NonNull U t) {} }",
        "\tclass Y extends X<String> { void m(@NonNull String u) {} }",
    );
    assert_eq!(
        type_use_problems(&jdk, "V", SEVERAL_TOP_LEVEL_CLASSES),
        [
            v,
            "\t                     ^^^^^^",
            "Null constraint mismatch: The type 'String' is not a valid substitute for the type parameter '@Nullable T'",
            v,
            "\t                                             ^^^^^^^^^^^^^^^",
            "Illegal redefinition of parameter t, inherited method from I<String> declares this parameter as @Nullable",
            w,
            "\t                                                     ^^^^^^^^^^",
            "Illegal redefinition of parameter t, inherited method from J<U> declares this parameter as @Nullable",
            y,
            "\t                  ^^^^^^",
            "Null constraint mismatch: The type 'String' is not a valid substitute for the type parameter '@Nullable U'",
            y,
            "\t                                   ^^^^^^^^^^^^^^^",
            "Illegal redefinition of parameter u, inherited method from X<String> declares this parameter as @Nullable",
        ]
    );
}

const DECLARATION_DEFAULTS: &str = r#"import org.eclipse.jdt.annotation.*;

abstract class Base {
    abstract @NonNull String f(@NonNull Integer p);
}

@NonNullByDefault
public class A2 {
    @NonNullByDefault({})
    Base field = new Base() {
        String f(Integer p) {
            return "";
        }
    };

    void m() {
        @NonNullByDefault({})
        Base local = new Base() {
            String f(Integer p) {
                return "";
            }
        };
    }
}
"#;

#[test]
fn field_and_local_defaults_reach_anonymous_classes() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let f = "\tString f(Integer p) {";
    assert_eq!(
        type_use_problems(&jdk, "A2", DECLARATION_DEFAULTS),
        [
            f,
            "\t^^^^^^",
            "The return type is incompatible with '@NonNull String' returned from Base.f(Integer) (mismatching null constraints)",
            f,
            "\t         ^^^^^^^",
            "Missing non-null annotation: inherited method from Base specifies this parameter as @NonNull",
            f,
            "\t^^^^^^",
            "The return type is incompatible with '@NonNull String' returned from Base.f(Integer) (mismatching null constraints)",
            f,
            "\t         ^^^^^^^",
            "Missing non-null annotation: inherited method from Base specifies this parameter as @NonNull",
        ]
    );
}

const FREE_TYPE_VARIABLE_DEFAULTS: &str = r#"import org.eclipse.jdt.annotation.*;
interface I3<T> { @Nullable T get(); void put(@Nullable T t); }
@NonNullByDefault
abstract class R3<T> implements I3<T> { public abstract T get(); public abstract void put(T t); }
"#;

#[test]
fn free_type_variables_take_no_conflicting_default() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    assert!(
        type_use_problems_with(
            &jdk,
            "R3",
            FREE_TYPE_VARIABLE_DEFAULTS,
            "-warn:+nullAnnot,+inheritNullAnnot"
        )
        .is_empty()
    );
}

const UNINITIALIZED_FIELDS: &str = r#"import org.eclipse.jdt.annotation.*;
enum Color { R, G }
public class F<T> {
	@NonNull Object a;
	static @NonNull Object s;
	T t;
	F(Color c) {
		switch (c) { case R: a = ""; break; case G: break; }
	}
	class Inner { @NonNull String q; }
}
"#;

#[test]
fn uninitialized_non_null_fields_are_reported_like_ecj() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let ctor = "\tF(Color c) {";
    assert_eq!(
        type_use_problems(&jdk, "F", UNINITIALIZED_FIELDS),
        [
            "\tstatic @NonNull Object s;",
            "\t                       ^",
            "The @NonNull field s may not have been initialized",
            ctor,
            "\t^^^^^^^^^^",
            ctor,
            "\t^^^^^^^^^^",
            "\tclass Inner { @NonNull String q; }",
            "\t                              ^",
            "The @NonNull field q may not have been initialized",
        ]
    );
}

const REDUNDANT_DEFAULTS: &str = r#"import org.eclipse.jdt.annotation.*;
@NonNullByDefault
public class Y {
	@NonNullByDefault class Inner {}
	@NonNullByDefault void foo(@NonNullByDefault Object o) {
		@NonNullByDefault Object l = new Object() { @NonNullByDefault Object g = ""; };
		l.hashCode();
	}
	@NonNullByDefault({DefaultLocation.PARAMETER}) Object f = new Object() { @NonNullByDefault({DefaultLocation.PARAMETER}) void k(int a) {} };
}
class Z {
	@NonNullByDefault void bar(String s) {
		class Bork {
			@NonNullByDefault void jubar() {}
		}
	}
}
"#;

#[test]
fn redundant_null_defaults_name_the_enclosing_default() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let foo = "\t@NonNullByDefault void foo(@NonNullByDefault Object o) {";
    let l = "\t@NonNullByDefault Object l = new Object() { @NonNullByDefault Object g = \"\"; };";
    assert_eq!(
        type_use_problems(&jdk, "Y", REDUNDANT_DEFAULTS),
        [
            "\t@NonNullByDefault class Inner {}",
            "\t^^^^^^^^^^^^^^^^^",
            "Nullness default is redundant with a default specified for the enclosing type Y",
            foo,
            "\t^^^^^^^^^^^^^^^^^",
            "Nullness default is redundant with a default specified for the enclosing type Y",
            foo,
            "\t                           ^^^^^^^^^^^^^^^^^",
            "Nullness default is redundant with a default specified for the enclosing method foo()",
            l,
            "\t^^^^^^^^^^^^^^^^^",
            "Nullness default is redundant with a default specified for the enclosing method foo(Object)",
            l,
            "\t                                            ^^^^^^^^^^^^^^^^^",
            "Nullness default is redundant with a default specified for the variable l",
            "\t@NonNullByDefault({DefaultLocation.PARAMETER}) Object f = new Object() { @NonNullByDefault({DefaultLocation.PARAMETER}) void k(int a) {} };",
            "\t                                                                         ^^^^^^^^^^^^^^^^^",
            "Nullness default is redundant with a default specified for the field f",
            "\t@NonNullByDefault void jubar() {}",
            "\t^^^^^^^^^^^^^^^^^",
            "Nullness default is redundant with a default specified for the enclosing method bar(String)",
        ]
    );
}

const REDUNDANT_TYPE_REFS: &str = r#"import java.util.*;
import org.eclipse.jdt.annotation.*;
import static org.eclipse.jdt.annotation.DefaultLocation.*;
@NonNullByDefault({TYPE_ARGUMENT, TYPE_BOUND, TYPE_PARAMETER, ARRAY_CONTENTS})
abstract class R<@NonNull A, B extends @NonNull Number> {
	abstract Map<@NonNull String, List<? extends @NonNull A>> m(String @NonNull [] @Nullable [] a);
	abstract <T> @NonNull String[] n(String @NonNull... v);
	abstract List<java.lang.@NonNull String> q(List<String @NonNull []> l);
}
"#;

#[test]
fn redundant_type_reference_annotations_follow_their_location() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let header = "\tabstract class R<@NonNull A, B extends @NonNull Number> {";
    let m = "\tabstract Map<@NonNull String, List<? extends @NonNull A>> m(String @NonNull [] @Nullable [] a);";
    let q = "\tabstract List<java.lang.@NonNull String> q(List<String @NonNull []> l);";
    let redundant =
        "The nullness annotation is redundant with a default that applies to this location";
    assert_eq!(
        type_use_problems(&jdk, "R", REDUNDANT_TYPE_REFS),
        [
            header,
            "\t                 ^^^^^^^^^^",
            redundant,
            header,
            "\t                                       ^^^^^^^^^^^^^^^",
            redundant,
            m,
            "\t             ^^^^^^^^^^^^^^^",
            redundant,
            m,
            "\t                                                                   ^^^^^^^^^^^^^^^^^^^^^^^^",
            redundant,
            "\tabstract <T> @NonNull String[] n(String @NonNull... v);",
            "\t                                        ^^^^^^^^^^^",
            redundant,
            q,
            "\t                        ^^^^^^^^^^^^^^^",
            redundant,
            q,
            "\t                                                       ^^^^^^^^^^^",
            redundant,
            q,
            "\t                                                       ^^^^^^^^^^^",
            redundant,
        ]
    );
}

const COMPACT_DEFAULTS: &str = r#"import org.eclipse.jdt.annotation.*;
@NonNullByDefault
record C(String s) {
	@NonNullByDefault C {
		@NonNullByDefault Object l = s;
	}
}
"#;

#[test]
fn compact_constructors_hold_their_own_default() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    assert_eq!(
        type_use_problems(&jdk, "C", COMPACT_DEFAULTS),
        [
            "\t@NonNullByDefault C {",
            "\t^^^^^^^^^^^^^^^^^",
            "Nullness default is redundant with a default specified for the enclosing type C",
            "\t@NonNullByDefault Object l = s;",
            "\t^^^^^^^^^^^^^^^^^",
            "Nullness default is redundant with a default specified for the enclosing method C(String)",
        ]
    );
}

const EMPTY_ALLOCATIONS: &str = r#"import org.eclipse.jdt.annotation.*;
import static org.eclipse.jdt.annotation.DefaultLocation.*;
@NonNullByDefault({ARRAY_CONTENTS, FIELD})
class E {
	String @NonNull [] @Nullable [] @NonNull [] x = new String[0][][];
	String @Nullable [] y = new String[1];
}
"#;

#[test]
fn array_allocations_without_initializer_take_no_contents_default() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let x = "\tString @NonNull [] @Nullable [] @NonNull [] x = new String[0][][];";
    let redundant =
        "The nullness annotation is redundant with a default that applies to this location";
    assert_eq!(
        type_use_problems(&jdk, "E", EMPTY_ALLOCATIONS),
        [
            x,
            "\t^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^",
            redundant,
            x,
            "\t       ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^",
            redundant,
            x,
            "\t                                ^^^^^^^^^^^",
            redundant,
            "\tString @Nullable [] y = new String[1];",
            "\t                        ^^^^^^^^^^^^^",
            "Null type safety (type annotations): The expression of type 'String[]' needs unchecked conversion to conform to '@NonNull String @Nullable[]'",
        ]
    );
}

const ALLOCATION_SUPERTYPES: &str = r#"import java.util.*;
import org.eclipse.jdt.annotation.*;
@NonNullByDefault
class S {
	void t(List<@NonNull Number> l) {}
	void u(AbstractList<@Nullable Number> y) {
		t(new ArrayList<@Nullable Number>());
		List<@NonNull Number> b = y;
	}
}
"#;

#[test]
fn allocations_are_non_null_and_mismatches_name_the_supertype() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    assert_eq!(
        type_use_problems(&jdk, "S", ALLOCATION_SUPERTYPES),
        [
            "\tvoid t(List<@NonNull Number> l) {}",
            "\t            ^^^^^^^^^^^^^^^",
            "The nullness annotation is redundant with a default that applies to this location",
            "\tt(new ArrayList<@Nullable Number>());",
            "\t  ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^",
            "Null type mismatch (type annotations): required '@NonNull List<@NonNull Number>' but this expression has type '@NonNull ArrayList<@Nullable Number>', corresponding supertype is 'List<@Nullable Number>'",
            "\tList<@NonNull Number> b = y;",
            "\t     ^^^^^^^^^^^^^^^",
            "The nullness annotation is redundant with a default that applies to this location",
            "\tList<@NonNull Number> b = y;",
            "\t                          ^",
            "Null type mismatch (type annotations): required 'List<@NonNull Number>' but this expression has type '@NonNull AbstractList<@Nullable Number>', corresponding supertype is 'List<@Nullable Number>'",
        ]
    );
}

const WILDCARD_CONFLICTS: &str = r#"import java.util.*;
import org.eclipse.jdt.annotation.*;
@NonNullByDefault
class V {
	void h(List<@Nullable ? extends @NonNull String> a, List<@NonNull ? super @Nullable String> b, List<@Nullable ? extends String> c) {}
}
"#;

#[test]
fn wildcard_bounds_conflicting_with_the_wildcard_are_reported() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let h = "\tvoid h(List<@Nullable ? extends @NonNull String> a, List<@NonNull ? super @Nullable String> b, List<@Nullable ? extends String> c) {}";
    assert_eq!(
        type_use_problems(&jdk, "V", WILDCARD_CONFLICTS),
        [
            h,
            "\t                                ^^^^^^^^^^^^^^^",
            "The nullness annotation is redundant with a default that applies to this location",
            h,
            "\t                                ^^^^^^^^",
            "This nullness annotation conflicts with a '@Nullable' annotation which is effective on the same type parameter ",
            h,
            "\t                                                                          ^^^^^^^^^",
            "This nullness annotation conflicts with a '@NonNull' annotation which is effective on the same type parameter ",
        ]
    );
}

const MEMBER_SUPERTYPES: &str = r#"import java.util.*;
import org.eclipse.jdt.annotation.*;
class P<T> {
	class I extends ArrayList<T> {}
	@SuppressWarnings("rawtypes")
	void m(P<@NonNull String>.I i, P<@Nullable String>.I j, P.I r) {
		List<@NonNull String> a = i;
		List<@NonNull String> b = j;
		List<@NonNull String> c = r;
	}
}
"#;

#[test]
fn member_supertypes_take_the_outer_type_arguments() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let problems = type_use_problems(&jdk, "P", MEMBER_SUPERTYPES);
    let nulls: Vec<&String> = problems.iter().filter(|l| l.starts_with("Null")).collect();
    assert_eq!(
        nulls,
        [
            "Null type mismatch (type annotations): required 'List<@NonNull String>' but this expression has type 'P<@Nullable String>.I', corresponding supertype is 'List<@Nullable String>'",
        ]
    );
}

const REVIEW_CASES: &str = r#"import java.util.*;
import java.lang.annotation.*;
import org.eclipse.jdt.annotation.*;
@Target(ElementType.TYPE_USE) @interface Foo {}
class K<T> {
	static <X> List<X> wrap(X x) { return new ArrayList<>(); }
	void m(List<@Nullable ? extends String @NonNull []> w, ArrayList<T> x, boolean b) {
		List<@Nullable Object> l = wrap(new Object());
		List<@Nullable Object> f = wrap(new @Foo Object());
		List<@Nullable Object> c = wrap(b ? new Object() : new Object());
		ArrayList<@NonNull T> e = x;
	}
}
"#;

#[test]
fn allocations_do_not_drive_inference_and_array_bounds_stay_silent() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let problems = type_use_problems(&jdk, "K", REVIEW_CASES);
    assert!(
        !problems
            .iter()
            .any(|l| l.starts_with("Null type mismatch") || l.starts_with("This nullness"))
    );
    assert!(problems.iter().any(|l| l
        == "Null type safety (type annotations): The expression of type 'ArrayList<T>' needs unchecked conversion to conform to 'ArrayList<@NonNull T>'"));
}

const TARGET_INFERENCE: &str = r#"import java.util.*;
import org.eclipse.jdt.annotation.*;
@NonNullByDefault
class A {
	static <X> List<X> wrap(X x) { return new ArrayList<>(); }
	List<@Nullable Object> f = wrap(new Object());
	List<@Nullable Object> g = new ArrayList<>();
	List<@Nullable Object> r() { return wrap(new Object()); }
	void take(List<@Nullable Object> l) {}
	void m(@Nullable String s) {
		List<@Nullable Object> l = wrap(new Object());
		l = wrap(new Object());
		g = wrap(new Object());
		take(wrap(new Object()));
		List<@NonNull String> n = wrap(s);
	}
}
"#;

#[test]
fn generic_invocations_infer_nullness_from_their_target() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let problems = type_use_problems(&jdk, "A", TARGET_INFERENCE);
    let nulls: Vec<&String> = problems.iter().filter(|l| l.starts_with("Null")).collect();
    assert_eq!(
        nulls,
        [
            "Null type mismatch (type annotations): required '@NonNull String' but this expression has type '@Nullable String'",
        ]
    );
}

const EXPLICIT_TYPE_ARGUMENTS: &str = r#"import java.util.*;
import org.eclipse.jdt.annotation.*;
@NonNullByDefault
public class B {
	static <T> List<T> wrap(T t) { return new ArrayList<>(); }
	void m(Object o) {
		List<@Nullable Object> l = B.<@NonNull Object>wrap(o);
		List<@Nullable Object> l2;
		l2 = B.<@NonNull Object>wrap(o);
		List<@Nullable Object> l3 = B.wrap(o);
	}
	List<@Nullable Object> r(Object o) {
		return B.<@NonNull Object>wrap(o);
	}
}
"#;

#[test]
fn explicit_type_arguments_are_not_inferred_from_the_target() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let problems = type_use_problems(&jdk, "B", EXPLICIT_TYPE_ARGUMENTS);
    let nulls: Vec<&String> = problems.iter().filter(|l| l.starts_with("Null")).collect();
    let m = "Null type mismatch (type annotations): required 'List<@Nullable Object>' but this expression has type '@NonNull List<@NonNull Object>'";
    let r = "Null type mismatch (type annotations): required '@NonNull List<@Nullable Object>' but this expression has type '@NonNull List<@NonNull Object>'";
    assert_eq!(nulls, [m, m, r]);
}

const TARGET_KINDS: &str = r#"import java.util.*;
import org.eclipse.jdt.annotation.*;
@NonNullByDefault
public class N {
	static <X> List<X> wrap(X x) { return new ArrayList<>(); }
	static <T> T take2(T t) { return t; }
	static void take(List<@Nullable Object> l) {}
	void m(@Nullable String s, Object o) {
		var l = wrap(s);
		List<@NonNull String> k = l;
		l = null;
		List<@Nullable String> l1 = take2(wrap(s));
		List<@NonNull String> l2 = take2(wrap(s));
		take(take2(wrap(o)));
		if (wrap(s) instanceof List<?> p) { p.size(); }
		switch (wrap(s)) { case List<?> q -> q.size(); }
	}
}
"#;

#[test]
fn var_locals_and_pattern_temps_are_no_targets_and_nested_calls_share_them() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let problems = type_use_problems(&jdk, "N", TARGET_KINDS);
    let nulls: Vec<&String> = problems.iter().filter(|l| l.starts_with("Null")).collect();
    assert_eq!(
        nulls,
        [
            "Null type mismatch (type annotations): required 'List<@NonNull String>' but this expression has type '@NonNull List<@Nullable String>'",
            "Null type mismatch: required '@NonNull List<@Nullable String>' but the provided value is null",
            "Null type mismatch (type annotations): required '@NonNull String' but this expression has type '@Nullable String'",
        ]
    );
}

const TARGET_BOUNDS: &str = r#"import java.util.*;
import org.eclipse.jdt.annotation.*;
@NonNullByDefault
public class R {
	static <T> T first(List<T> l) { return l.get(0); }
	static <X> List<X> same(List<X> l) { return l; }
	void m(List<String> ln, List<@Nullable String> list) {
		var l = new ArrayList<String>();
		l = null;
		@Nullable Object o = first(same(ln));
		var r = (Runnable) () -> { for (@NonNull String x : list) x.length(); };
	}
}
"#;

#[test]
fn upper_bounds_from_the_target_do_not_fix_nested_arguments() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let problems = type_use_problems(&jdk, "R", TARGET_BOUNDS);
    let nulls: Vec<&String> = problems.iter().filter(|l| l.starts_with("Null")).collect();
    assert_eq!(
        nulls,
        [
            "Null type mismatch: required '@NonNull ArrayList<@NonNull String>' but the provided value is null",
            "Null type mismatch (type annotations): required '@NonNull String' but this expression has type '@Nullable String'",
        ]
    );
}

const ANNOTATED_TYPE_VARIABLES: &str = r#"import java.util.*;
import org.eclipse.jdt.annotation.*;
interface Lib {
	<T> T a(@NonNull T in);
	<T extends Collection<?>> T b(@NonNull T in);
}
public class U {
	@NonNull Collection<?> t(Lib lib, @Nullable Collection<String> in, @Nullable String s) {
		lib.a(s);
		return lib.b(in);
	}
	@NonNull Collection<?> v(Lib lib, @Nullable Collection<String> in) {
		Collection<?> c = lib.b(in);
		return c;
	}
}
"#;

#[test]
fn annotated_type_variable_parameters_take_null_hints_from_both_sides() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let problems = type_use_problems(&jdk, "U", ANNOTATED_TYPE_VARIABLES);
    let nulls: Vec<&String> = problems.iter().filter(|l| l.starts_with("Null")).collect();
    assert_eq!(
        nulls,
        [
            "Null type mismatch (type annotations): required '@NonNull String' but this expression has type '@Nullable String'",
            "Null type safety (type annotations): The expression of type 'Collection<String>' needs unchecked conversion to conform to '@NonNull Collection<?>'",
            "Null type mismatch (type annotations): required '@NonNull Collection<String>' but this expression has type '@Nullable Collection<String>'",
            "Null type mismatch (type annotations): required '@NonNull Collection<String>' but this expression has type '@Nullable Collection<String>'",
            "Null type mismatch: required '@NonNull Collection<?>' but the provided value is inferred as @Nullable",
        ]
    );
}

const VARARGS_AND_EQUAL_NULLNESS: &str = r#"import java.util.*;
import org.eclipse.jdt.annotation.*;
public class V {
	static <T> T id(T t) { return t; }
	static void f(@NonNull String... xs) {}
	static <T> T check(@Nullable T x) { throw new RuntimeException(); }
	static <T> T head(List<@Nullable T> l) { throw new RuntimeException(); }
	void m(@Nullable String x, List<@Nullable String> l) {
		String.format("%s", id(x));
		f(id(x));
		f("a", id(x));
		check(x).length();
		head(l).length();
	}
}
"#;

#[test]
fn varargs_elements_and_equal_nullness_on_type_variables_follow_ecj() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let problems = type_use_problems(&jdk, "V", VARARGS_AND_EQUAL_NULLNESS);
    let nulls: Vec<&String> = problems
        .iter()
        .filter(|l| l.starts_with("Null") || l.starts_with("Potential"))
        .collect();
    let unchecked = "Null type safety (type annotations): The expression of type 'String' needs unchecked conversion to conform to '@NonNull String'";
    assert_eq!(nulls, [unchecked, unchecked]);
}

const UNSUPPORTED_LOCATIONS: &str = r#"import org.eclipse.jdt.annotation.*;
import java.io.*;
import java.util.*;
interface MyList<T> extends Collection<T> { T get(int i); }
public @NonNull class X {
	class Inner {}
	@NonNull X.Inner f;
	X x = new @NonNull X();
	Inner i = this.new @Nullable Inner();
	void receiver(@Nullable X this, Object o, X y, @NonNull X n, Collection<X> c) {
		boolean b = o instanceof @NonNull X;
		b |= y instanceof @NonNull X;
		b |= n instanceof @NonNull X;
		b |= y instanceof @Nullable X;
		b |= c instanceof MyList<@NonNull X> m;
		b |= o instanceof X @NonNull [];
	}
	static X supply() { return new X(); }
	void consume(java.util.function.Supplier<X> s) { consume(@NonNull X::supply); }
	void throwsDecl() throws @Nullable IOException {}
	void c() { try { throwsDecl(); } catch (@NonNull IOException ioe) {} }
}
"#;

#[test]
fn null_annotations_at_unsupported_locations_are_reported() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let problems = type_use_problems(&jdk, "X", UNSUPPORTED_LOCATIONS);
    let found: Vec<&String> = problems
        .iter()
        .filter(|l| l.contains("not applicable at this location"))
        .collect();
    let at_type = "Nullness annotations are not applicable at this location";
    assert_eq!(
        found,
        [
            "The nullness annotation 'NonNull' is not applicable at this location",
            "The nullness annotation 'NonNull' is not applicable at this location, it must be placed directly before the nested type name.",
            "The nullness annotation 'NonNull' is not applicable at this location",
            "The nullness annotation 'Nullable' is not applicable at this location",
            at_type,
            at_type,
            at_type,
            at_type,
            at_type,
            at_type,
            at_type,
            at_type,
        ]
    );
}

const UNSUPPORTED_INSTANCEOF: &str = r#"import org.eclipse.jdt.annotation.*;
import java.io.*;
public class Z {
	class Inner {}
	@NonNull Z.Inner[] f;
	boolean m(Object o, Z[] zs, Object[] os, @NonNull Z[] nzs) {
		boolean b = o instanceof @NonNull String s;
		b |= this instanceof @NonNull Z;
		b |= zs instanceof @NonNull Z[];
		b |= os instanceof Z @NonNull [];
		b |= nzs instanceof @NonNull Z[];
		b |= o instanceof Z.@NonNull Inner;
		return b;
	}
	<T extends Z> boolean t(T t) { return t instanceof @NonNull Z; }
	<T extends Z> boolean u(@NonNull T t) { return t instanceof @NonNull Z; }
	void c() { try { if (f == null) throw new IOException(); } catch (@NonNull IOException | RuntimeException e) {} }
}
"#;

#[test]
fn instanceof_null_annotations_follow_ecj_redundancy() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let problems = type_use_problems(&jdk, "Z", UNSUPPORTED_INSTANCEOF);
    let found: Vec<&String> = problems
        .iter()
        .filter(|l| l.contains("not applicable at this location"))
        .collect();
    let at_type = "Nullness annotations are not applicable at this location";
    assert_eq!(
        found,
        [
            "The nullness annotation 'NonNull' is not applicable at this location, it must be placed directly before the nested type name.",
            at_type,
            at_type,
            at_type,
            at_type,
            at_type,
            at_type,
        ]
    );
}

const REDUNDANT_INSTANCEOF: &str = r#"import org.eclipse.jdt.annotation.*;
import java.io.*;
import java.util.*;
public class Y {
	class Inner {}
	<T> boolean m1(@NonNull T t) { return t instanceof @NonNull T; }
	<T, U extends T> boolean m2(@NonNull U u) { return u instanceof @NonNull T; }
	boolean m3(@NonNull String @NonNull [] a) { return a instanceof @NonNull Cloneable; }
	boolean m4(@NonNull String @NonNull [] a) { return a instanceof @NonNull Serializable; }
	boolean m5(List<? extends @NonNull Number> l) { return l.get(0) instanceof @NonNull Number; }
	boolean m7(Object y) { return y instanceof @NonNull Inner; }
	boolean m8(@NonNull Inner y) { return y instanceof @NonNull Inner; }
	boolean m9(String @NonNull [] a) { return a instanceof @NonNull Cloneable; }
	<T> boolean m10(T t) { return t instanceof @NonNull T; }
	boolean m11(Inner y) { return y instanceof Y.@NonNull Inner; }
}
"#;

#[test]
fn redundant_instanceof_null_annotations_stay_silent() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let problems = type_use_problems(&jdk, "Y", REDUNDANT_INSTANCEOF);
    let lines: Vec<&String> = problems
        .iter()
        .filter(|l| l.contains("not applicable at this location"))
        .collect();
    assert_eq!(lines.len(), 3, "{problems:#?}");
}

const NULL_HINTS: &str = r#"import java.util.*;
import org.eclipse.jdt.annotation.*;
public abstract class H {
	static <T> List<@NonNull T> wrap(List<T> in) { throw new RuntimeException(); }
	abstract <T> T pick(@Nullable T a, T b);
	abstract <T> T id(T x);
	abstract <T> T id1(@NonNull T x);
	abstract <T> T va(T... xs);
	abstract <T> T mk();
	abstract <T> List<T> w(T x);
	abstract <T> T first(List<T> l);
	abstract <X> List<X> same(List<X> l);
	void m1(List<String> plain) { List<@NonNull String> r = wrap(plain); }
	void m2(@NonNull String s, @Nullable String n) { pick(s, n).length(); }
	void m3(@Nullable String n) { @NonNull String r = id(n); }
	void m4(@Nullable String n) { @NonNull String r = id(id(n)); }
	void m5(@Nullable String n) { @NonNull String r = va(n, "x"); }
	void m6() { @NonNull String r = id1(null); }
	void m7() { @NonNull String r = mk(); }
	void m8(@Nullable String n) { @NonNull String r = H.this.<String>id(n); }
	void m9(@NonNull String s) { List<String> r = id(w(s)); }
	void m10(List<@NonNull String> l) { @Nullable Object o = first(same(l)); }
	void m11(@NonNull String s) { @Nullable String r = id(s); }
}
"#;

#[test]
fn null_hints_of_generic_invocations_follow_ecj_bound_sets() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let problems = type_use_problems(&jdk, "H", NULL_HINTS);
    let nulls: Vec<&str> = problems
        .iter()
        .map(String::as_str)
        .skip_while(|l| !l.contains("void m"))
        .collect();
    assert_eq!(
        nulls,
        [
            "\tvoid m3(@Nullable String n) { @NonNull String r = id(n); }",
            "\t                                                  ^^^^^",
            "Null type safety (type annotations): The expression of type 'String' needs unchecked conversion to conform to '@NonNull String'",
            "\tvoid m4(@Nullable String n) { @NonNull String r = id(id(n)); }",
            "\t                                                  ^^^^^^^^^",
            "Null type safety (type annotations): The expression of type 'String' needs unchecked conversion to conform to '@NonNull String'",
            "\tvoid m5(@Nullable String n) { @NonNull String r = va(n, \"x\"); }",
            "\t                                                  ^^^^^^^^^^",
            "Null type safety (type annotations): The expression of type 'String' needs unchecked conversion to conform to '@NonNull String'",
            "\tvoid m6() { @NonNull String r = id1(null); }",
            "\t                                    ^^^^",
            "Null type mismatch: required '@NonNull String' but the provided value is null",
            "\tvoid m8(@Nullable String n) { @NonNull String r = H.this.<String>id(n); }",
            "\t                                                  ^^^^^^^^^^^^^^^^^^^^",
            "Null type safety (type annotations): The expression of type 'String' needs unchecked conversion to conform to '@NonNull String'",
            "\tvoid m9(@NonNull String s) { List<String> r = id(w(s)); }",
            "\t                                                 ^^^^",
            "Unsafe null type conversion (type annotations): The value of type 'List<@NonNull String>' is made accessible using the less-annotated type 'List<String>'",
        ]
    );
}

const DECLARATION_HINTS: &str = r#"import org.eclipse.jdt.annotation.*;
public abstract class D {
	abstract <T> T id(@NonNull T x);
	abstract <T> T mk();
	abstract <T> T plain(T x);
	void m1(@Nullable String n) { id(n).length(); }
	void m2() { @NonNull String r = id(null); }
	void m3() { @NonNull String r = mk(); }
	void m4(@Nullable String n) { @NonNull String r = plain(n); }
	void m5(@Nullable String n) { @NonNull String r = this.<String>plain(n); }
}
"#;

#[test]
fn declaration_annotations_bind_type_variables_without_null_hints() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let mut args = vec!["-warn:+nullAnnot".to_string(), "-cp".into(), "src".into()];
    args.extend(write_annotations(
        work.path(),
        "src",
        "org.eclipse.jdt.annotation",
        "{ElementType.METHOD, ElementType.PARAMETER, ElementType.FIELD, ElementType.LOCAL_VARIABLE}",
    ));
    write(work.path(), "src/D.java", DECLARATION_HINTS);
    args.push("src/D.java".into());
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    assert_eq!(
        ecj_problems(&jdk, work.path(), &args),
        [
            "\tvoid m1(@Nullable String n) { id(n).length(); }",
            "\t                                 ^",
            "Null type mismatch: required '@NonNull String' but the provided value is specified as @Nullable",
            "\tvoid m2() { @NonNull String r = id(null); }",
            "\t                                ^^^^^^^^",
            "Null type safety: The expression of type 'String' needs unchecked conversion to conform to '@NonNull String'",
            "\tvoid m2() { @NonNull String r = id(null); }",
            "\t                                   ^^^^",
            "Null type mismatch: required '@NonNull String' but the provided value is null",
            "\tvoid m3() { @NonNull String r = mk(); }",
            "\t                                ^^^^",
            "Null type safety: The expression of type 'String' needs unchecked conversion to conform to '@NonNull String'",
            "\tvoid m4(@Nullable String n) { @NonNull String r = plain(n); }",
            "\t                                                  ^^^^^^^^",
            "Null type safety: The expression of type 'String' needs unchecked conversion to conform to '@NonNull String'",
            "\tvoid m5(@Nullable String n) { @NonNull String r = this.<String>plain(n); }",
            "\t                                                  ^^^^^^^^^^^^^^^^^^^^^",
            "Null type safety: The expression of type 'String' needs unchecked conversion to conform to '@NonNull String'",
        ]
    );
}

const NESTED_HINTS: &str = r#"import java.util.*;
import org.eclipse.jdt.annotation.*;
interface Coll<A, R> {}
interface Src { <A1, R1> R1 collect(Coll<A1, R1> c); }
public abstract class G {
	abstract <X> List<X> same(List<X> l);
	abstract <T> T first(List<T> l);
	abstract <T> Coll<?, List<T>> toList();
	void a(List<String> a) { List<? extends @Nullable Object> r = same(a); }
	void b(List<String> a) { @Nullable Object o = first(same(a)); }
	void d(List<String> a) { @NonNull Object o = first(same(a)); }
	void e(Src s) { List<@NonNull String> l = s.collect(toList()); }
	void f(List<String> a) { @Nullable String r = first(a); }
	void g(List<String> a) { @NonNull String r = first(a); }
}
"#;

#[test]
fn nested_generic_invocations_share_bounds_like_ecj() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    assert_eq!(
        type_use_problems(&jdk, "G", NESTED_HINTS),
        [
            "\tvoid d(List<String> a) { @NonNull Object o = first(same(a)); }",
            "\t                                                   ^^^^^^^",
            "Null type safety (type annotations): The expression of type 'List<String>' needs unchecked conversion to conform to 'List<@NonNull String>'",
            "\tvoid f(List<String> a) { @Nullable String r = first(a); }",
            "\t                                                    ^",
            "Null type safety (type annotations): The expression of type 'List<String>' needs unchecked conversion to conform to 'List<@Nullable String>'",
            "\tvoid g(List<String> a) { @NonNull String r = first(a); }",
            "\t                                                   ^",
            "Null type safety (type annotations): The expression of type 'List<String>' needs unchecked conversion to conform to 'List<@NonNull String>'",
        ]
    );
}

const REVIEW_C: &str = r#"import java.util.*;
import java.util.function.*;
import org.eclipse.jdt.annotation.*;
@NonNullByDefault
class C {
	<T> List<T> rec(T x) { @Nullable T n = null; List<@NonNull T> l = rec(n); return l; }
}
"#;

const REVIEW_D: &str = r#"import java.util.*;
import java.util.function.*;
import org.eclipse.jdt.annotation.*;
public abstract class D {
	abstract <T> T make();
	abstract <T> T pick(T a, T b);
	void a() { @NonNull String s = Arrays.asList(new @Nullable String[]{"a"}).get(0); }
	void b() { @NonNull String s = Arrays.asList(new String[]{null}).get(0); }
	void c(boolean c) { @NonNull String s = c ? make() : "x"; }
	void d() { Supplier<@NonNull String> sp = () -> make(); }
	void e(List<@NonNull String> a, List<@Nullable String> b) { pick(a, b).add(null); pick(b, a).add(null); }
	void f(List<@NonNull String> a, List<@Nullable String> b) { List<@NonNull String> x = pick(a, b); List<@NonNull String> y = pick(b, a); }
	<T> T id(T t) { return t; }
	void g() { Function<String, String> f = this::<@Nullable String>id; @NonNull String s = f.apply("x"); }
}
"#;

const REVIEW_E: &str = r#"import java.util.*;
import java.util.function.*;
import org.eclipse.jdt.annotation.*;
public abstract class E {
	abstract <T> T make();
	abstract <T> T id(T t);
	void c(boolean c) { @NonNull String s = c ? make() : "x"; }
	void c2(boolean c, @Nullable String n) { @NonNull String s = c ? id(n) : "x"; }
	void c3(int i) { @NonNull String s = switch (i) { case 0 -> make(); default -> "y"; }; }
	void d() { Supplier<@NonNull String> sp = () -> make(); }
	void d2(@Nullable String n) { Supplier<@NonNull String> sp = () -> id(n); }
	void d3(@Nullable String n) { Supplier<@NonNull String> sp = () -> { return id(n); }; }
}
"#;

#[test]
fn recursion_explicit_arrays_and_poly_positions_follow_ecj() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let cases: Vec<(&str, &str, Vec<&str>)> = vec![
        (
            "C",
            REVIEW_C,
            vec![
                "\t<T> List<T> rec(T x) { @Nullable T n = null; List<@NonNull T> l = rec(n); return l; }",
                "\t                                                                      ^",
                "Null type mismatch: required '@NonNull T' but the provided value is null",
            ],
        ),
        (
            "D",
            REVIEW_D,
            vec![
                "\tvoid a() { @NonNull String s = Arrays.asList(new @Nullable String[]{\"a\"}).get(0); }",
                "\t                               ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^",
                "Null type mismatch (type annotations): required '@NonNull String' but this expression has type '@Nullable String'",
                "\tvoid b() { @NonNull String s = Arrays.asList(new String[]{null}).get(0); }",
                "\t                               ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^",
                "Null type safety (type annotations): The expression of type 'String' needs unchecked conversion to conform to '@NonNull String'",
                "\tvoid e(List<@NonNull String> a, List<@Nullable String> b) { pick(a, b).add(null); pick(b, a).add(null); }",
                "\t                                                                    ^",
                "Null type mismatch (type annotations): required 'List<@NonNull String>' but this expression has type 'List<@Nullable String>'",
                "\tvoid e(List<@NonNull String> a, List<@Nullable String> b) { pick(a, b).add(null); pick(b, a).add(null); }",
                "\t                                                                           ^^^^",
                "Null type mismatch: required '@NonNull String' but the provided value is null",
                "\tvoid e(List<@NonNull String> a, List<@Nullable String> b) { pick(a, b).add(null); pick(b, a).add(null); }",
                "\t                                                                                          ^",
                "Null type mismatch (type annotations): required 'List<@Nullable String>' but this expression has type 'List<@NonNull String>'",
                "\tvoid f(List<@NonNull String> a, List<@Nullable String> b) { List<@NonNull String> x = pick(a, b); List<@NonNull String> y = pick(b, a); }",
                "\t                                                                                              ^",
                "Null type mismatch (type annotations): required 'List<@NonNull String>' but this expression has type 'List<@Nullable String>'",
                "\tvoid f(List<@NonNull String> a, List<@Nullable String> b) { List<@NonNull String> x = pick(a, b); List<@NonNull String> y = pick(b, a); }",
                "\t                                                                                                                            ^^^^^^^^^^",
                "Null type mismatch (type annotations): required 'List<@NonNull String>' but this expression has type 'List<@Nullable String>'",
                "\tvoid f(List<@NonNull String> a, List<@Nullable String> b) { List<@NonNull String> x = pick(a, b); List<@NonNull String> y = pick(b, a); }",
                "\t                                                                                                                                    ^",
                "Null type mismatch (type annotations): required 'List<@Nullable String>' but this expression has type 'List<@NonNull String>'",
                "\tvoid g() { Function<String, String> f = this::<@Nullable String>id; @NonNull String s = f.apply(\"x\"); }",
                "\t                                                                                        ^^^^^^^^^^^^",
                "Null type safety (type annotations): The expression of type 'String' needs unchecked conversion to conform to '@NonNull String'",
            ],
        ),
        (
            "E",
            REVIEW_E,
            vec![
                "\tvoid c2(boolean c, @Nullable String n) { @NonNull String s = c ? id(n) : \"x\"; }",
                "\t                                                                 ^^^^^",
                "Null type safety (type annotations): The expression of type 'String' needs unchecked conversion to conform to '@NonNull String'",
                "\tvoid d2(@Nullable String n) { Supplier<@NonNull String> sp = () -> id(n); }",
                "\t                                                                   ^^^^^",
                "Null type safety (type annotations): The expression of type 'String' needs unchecked conversion to conform to '@NonNull String'",
                "\tvoid d3(@Nullable String n) { Supplier<@NonNull String> sp = () -> { return id(n); }; }",
                "\t                                                                            ^^^^^",
                "Null type safety (type annotations): The expression of type 'String' needs unchecked conversion to conform to '@NonNull String'",
            ],
        ),
    ];
    for (name, source, expected) in cases {
        assert_eq!(type_use_problems(&jdk, name, source), expected, "{name}");
    }
}

const ARRAY_INITIALIZERS: &str = r#"import org.eclipse.jdt.annotation.*;
public class X {
	void foo(@Nullable String n, @NonNull String [] @NonNull [] p) {
		@NonNull String @NonNull [] s = new @NonNull String [] { null, n, "a" };
		@NonNull String @NonNull [][] s2 = new @NonNull String [] @NonNull [] { null, { null} };
		String[] t = new String[] { null };
		@NonNull String @NonNull [][] s3 = p;
	}
}
"#;

#[test]
fn array_initializer_elements_are_checked_against_the_element_type() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let problems = type_use_problems(&jdk, "X", ARRAY_INITIALIZERS);
    let nulls: Vec<&String> = problems
        .iter()
        .filter(|l| l.starts_with("Null") || l.starts_with("Unsafe"))
        .collect();
    let less = "Unsafe null type conversion (type annotations): The value of type '@NonNull String [] @NonNull[]' is made accessible using the less-annotated type '@NonNull String @NonNull[] []'";
    assert_eq!(
        nulls,
        [
            "Null type mismatch: required '@NonNull String' but the provided value is null",
            "Null type mismatch (type annotations): required '@NonNull String' but this expression has type '@Nullable String'",
            less,
            "Null type mismatch: required '@NonNull String @NonNull[]' but the provided value is null",
            "Null type mismatch: required '@NonNull String' but the provided value is null",
            less,
        ]
    );
}

const FIELD_REACH: &str = r#"import org.eclipse.jdt.annotation.*;
public class B {
	final Object zf;
	@NonNull Object a;
	final Object bf;
	@NonNull Object c;
	B(int x) {
		if (x > 0) return;
	}
}
class D {
	final Object zf;
	@NonNull Object a;
}
"#;

const INITIALIZER_DEFAULTS: &str = r#"import org.eclipse.jdt.annotation.*;
enum E { A, B }
class Base { void m(Object o) {} }
@NonNullByDefault
public class S {
	E e = E.A;
	int k = switch (e) { case A -> 1; case B -> 2; };
	@NonNull Object a;
	S() { super(); }
	{ @NonNullByDefault({}) Base b = new Base() { void m(Object o) {} }; b.m(null); }
	java.util.function.Supplier<Base> s = () -> new Base() { void m(Object o) {} };
	@NonNullByDefault({}) java.util.function.Supplier<Base> s2 = () -> new Base() { void m(Object o) {} };
}
"#;

#[test]
fn constructors_report_unassigned_fields_in_name_order_like_ecj() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let ctor = "\tB(int x) {";
    let caret = "\t^^^^^^^^";
    assert_eq!(
        type_use_problems(&jdk, "B", FIELD_REACH),
        [
            ctor,
            caret,
            "The @NonNull field a may not have been initialized",
            ctor,
            caret,
            "The blank final field bf may not have been initialized",
            ctor,
            caret,
            "The @NonNull field c may not have been initialized",
            ctor,
            caret,
            "The blank final field zf may not have been initialized",
            "\tfinal Object zf;",
            "\t             ^^",
            "The blank final field zf may not have been initialized",
            "\t@NonNull Object a;",
            "\t                ^",
            "The @NonNull field a may not have been initialized",
        ]
    );
}

#[test]
fn initializers_keep_their_own_defaults_and_switches() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    assert_eq!(
        type_use_problems(&jdk, "S", INITIALIZER_DEFAULTS),
        [
            "\t@NonNull Object a;",
            "\t^^^^^^^^^^^^^^^",
            "The nullness annotation is redundant with a default that applies to this location",
            "\tS() { super(); }",
            "\t^^^",
            "The @NonNull field a may not have been initialized",
            "\tjava.util.function.Supplier<Base> s = () -> new Base() { void m(Object o) {} };",
            "\t                                                                ^^^^^^",
            "Illegal redefinition of parameter o, inherited method from Base does not constrain this parameter",
        ]
    );
}

#[test]
fn contradictory_inferred_null_annotations_follow_ecj() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    assert_eq!(
        type_use_problems(&jdk, "C", CONTRADICTIONS),
        [
            "\tFn<@Nullable String> field = t -> t;",
            "\t   ^^^^^^^^^^^^^^^^",
            "Null constraint mismatch: The type '@Nullable String' is not a valid substitute for the type parameter '@NonNull T'",
            "\tFn<@Nullable String> field = t -> t;",
            "\t                             ^^^^^^",
            "Contradictory null annotations: function type was inferred as '@NonNull @Nullable String (@NonNull @Nullable String)', but only one of '@NonNull' and '@Nullable' can be effective at any location",
            "\tFn<? extends @Nullable String> wild = t -> t;",
            "\t                                      ^^^^^^",
            "Contradictory null annotations: function type was inferred as '@NonNull @Nullable String (@NonNull @Nullable String)', but only one of '@NonNull' and '@Nullable' can be effective at any location",
            "\tMixed mixed = x -> { x.add(null); };",
            "\t              ^^^^^^^^^^^^^^^^^^^^^",
            "Contradictory null annotations: function type was inferred as 'void (ArrayList<@NonNull @Nullable Integer>)', but only one of '@NonNull' and '@Nullable' can be effective at any location",
            "\tMixed mixed = x -> { x.add(null); };",
            "\t                     ^^^^^^^^^^^",
            "Contradictory null annotations: method was inferred as 'boolean add(@NonNull @Nullable Integer)', but only one of '@NonNull' and '@Nullable' can be effective at any location",
            "\tvoid members(Box<@NonNull String> b) {",
            "\t                 ^^^^^^^^^^^^^^^",
            "Null constraint mismatch: The type '@NonNull String' is not a valid substitute for the type parameter '@Nullable T'",
            "\tb.get();",
            "\t^^^^^^^",
            "Contradictory null annotations: method was inferred as '@Nullable @NonNull String get()', but only one of '@NonNull' and '@Nullable' can be effective at any location",
            "\tb.put(\"x\");",
            "\t^^^^^^^^^^",
            "Contradictory null annotations: method was inferred as 'void put(@Nullable @NonNull String)', but only one of '@NonNull' and '@Nullable' can be effective at any location",
            "\tnew Box<@NonNull String>(\"x\");",
            "\t^^^^^^^^^^^^^^^^^^^^^^^^^^^^^",
            "Contradictory null annotations: method was inferred as 'void <init>(@Nullable @NonNull String)', but only one of '@NonNull' and '@Nullable' can be effective at any location",
            "\tnew Box<@NonNull String>(\"x\");",
            "\t        ^^^^^^^^^^^^^^^",
            "Null constraint mismatch: The type '@NonNull String' is not a valid substitute for the type parameter '@Nullable T'",
            "\tb.gen(1, \"a\");",
            "\t         ^^^",
            "Contradictory null annotations: method was inferred as '@NonNull Integer gen(@NonNull Integer, @Nullable @NonNull String)', but only one of '@NonNull' and '@Nullable' can be effective at any location",
            "\tFn<@Nullable String> ret() { return t -> t; }",
            "\t   ^^^^^^^^^^^^^^^^",
            "Null constraint mismatch: The type '@Nullable String' is not a valid substitute for the type parameter '@NonNull T'",
            "\tFn<@Nullable String> ret() { return t -> t; }",
            "\t                                    ^^^^^^",
            "Contradictory null annotations: function type was inferred as '@NonNull @Nullable String (@NonNull @Nullable String)', but only one of '@NonNull' and '@Nullable' can be effective at any location",
            "\t<U> U infer(Fn<U> f) { throw new RuntimeException(); }",
            "\t               ^",
            "Null constraint mismatch: The type 'U' is not a valid substitute for the type parameter '@NonNull T'",
            "\tvoid call() { @Nullable String s = infer(t -> t); }",
            "\t                                         ^^^^^^",
            "Contradictory null annotations: function type was inferred as '@NonNull @Nullable String (@NonNull @Nullable String)', but only one of '@NonNull' and '@Nullable' can be effective at any location",
        ]
    );
}

#[test]
fn null_against_captures_and_bounded_type_variables_follows_ecj() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    assert_eq!(
        type_use_problems(&jdk, "P", CAPTURED_NULLS),
        [
            "\tl0.add(null); l1.add(null); l2.add(null); l3.add(null); l4.add(null); l5.add(null); l6.add(null);",
            "\t       ^^^^",
            "Null type mismatch (type annotations): 'null' is not compatible to the free type variable '?'",
            "\tl0.add(null); l1.add(null); l2.add(null); l3.add(null); l4.add(null); l5.add(null); l6.add(null);",
            "\t                     ^^^^",
            "Null type mismatch: required '? extends @Nullable A' but the provided value is null",
            "\tl0.add(null); l1.add(null); l2.add(null); l3.add(null); l4.add(null); l5.add(null); l6.add(null);",
            "\t                                   ^^^^",
            "Null type mismatch: required '? super @NonNull A' but the provided value is null",
            "\tl0.add(null); l1.add(null); l2.add(null); l3.add(null); l4.add(null); l5.add(null); l6.add(null);",
            "\t                                                               ^^^^",
            "Null type mismatch (type annotations): 'null' is not compatible to the free type variable '? extends A'",
            "\tl0.add(null); l1.add(null); l2.add(null); l3.add(null); l4.add(null); l5.add(null); l6.add(null);",
            "\t                                                                                           ^^^^",
            "Null type mismatch: required '@NonNull ?' but the provided value is null",
            "\t<T extends @Nullable A> T a1() { return null; }",
            "\t                                        ^^^^",
            "Null type mismatch: required 'T extends @Nullable A' but the provided value is null",
            "\t<T extends @NonNull A> T a2() { return null; }",
            "\t                                       ^^^^",
            "Null type mismatch: required 'T extends @NonNull A' but the provided value is null",
            "\t<T extends List<@Nullable A>> T a3() { return null; }",
            "\t                                              ^^^^",
            "Null type mismatch: required 'T extends List<@Nullable A>' but the provided value is null",
            "\t<T extends A & @Nullable Comparable<T>> T a4() { return null; }",
            "\t                                                        ^^^^",
            "Null type mismatch (type annotations): 'null' is not compatible to the free type variable 'T'",
            "\t<T extends A> T a5() { return null; }",
            "\t                              ^^^^",
            "Null type mismatch (type annotations): 'null' is not compatible to the free type variable 'T'",
        ]
    );
}

#[test]
fn diamonds_and_functional_arguments_infer_nullness_like_ecj() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    assert_eq!(
        type_use_problems(&jdk, "I", INFERRED_POLY_ARGUMENTS),
        [
            "\tS2<@NonNull String> c = new S2<>(\"x\");",
            "\t   ^^^^^^^^^^^^^^^",
            "Null constraint mismatch: The type '@NonNull String' is not a valid substitute for the type parameter '@Nullable T'",
            "\tS2<@NonNull String> c = new S2<>(\"x\");",
            "\t                        ^^^^^^^^^^^^^",
            "Null type mismatch (type annotations): required 'S2<@NonNull String>' but this expression has type '@NonNull S2<@Nullable String>'",
            "\tBox<@NonNull String> d = new Box<>(ns);",
            "\t                                   ^^",
            "Null type mismatch (type annotations): required '@NonNull String' but this expression has type '@Nullable String'",
            "\tBox<@NonNull String> f = e;",
            "\t                         ^",
            "Null type mismatch (type annotations): required 'Box<@NonNull String>' but this expression has type '@NonNull Box<@Nullable String>'",
            "\t@NonNull Integer h = apply(\"x\", s -> nl(s));",
            "\t                     ^^^^^^^^^^^^^^^^^^^^^^",
            "Null type safety (type annotations): The expression of type 'Integer' needs unchecked conversion to conform to '@NonNull Integer'",
            "\t@NonNull Integer i = apply(\"x\", I::nl);",
            "\t                     ^^^^^^^^^^^^^^^^^",
            "Null type safety (type annotations): The expression of type 'Integer' needs unchecked conversion to conform to '@NonNull Integer'",
            "\t@NonNull String j = get(this::inst);",
            "\t                    ^^^^^^^^^^^^^^^",
            "Null type safety (type annotations): The expression of type 'String' needs unchecked conversion to conform to '@NonNull String'",
        ]
    );
}

#[test]
fn varargs_elements_take_the_component_type_as_target() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    assert_eq!(
        type_use_problems(&jdk, "V", VARARGS_TARGETS),
        [
            "\ttake(id(ns));",
            "\t     ^^^^^^",
            "Null type safety (type annotations): The expression of type 'String' needs unchecked conversion to conform to '@NonNull String'",
            "\ttake(\"a\", ns);",
            "\t          ^^",
            "Null type mismatch (type annotations): required '@NonNull String' but this expression has type '@Nullable String'",
        ]
    );
}

#[test]
fn captured_wildcard_names_and_varargs_functional_arguments_follow_ecj() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    assert_eq!(
        type_use_problems(&jdk, "W", WILDCARD_NAMES),
        [
            "\tstatic void many(Fn<@Nullable String>... fs) {}",
            "\t                    ^^^^^^^^^^^^^^^^",
            "Null constraint mismatch: The type '@Nullable String' is not a valid substitute for the type parameter '@NonNull T'",
            "\tstatic void many(Fn<@Nullable String>... fs) {}",
            "\t                                         ^^",
            "Type safety: Potential heap pollution via varargs parameter fs",
            "\tstatic void one(int x, Fn<@Nullable String> f) {}",
            "\t                          ^^^^^^^^^^^^^^^^",
            "Null constraint mismatch: The type '@Nullable String' is not a valid substitute for the type parameter '@NonNull T'",
            "\tnew Box<String @NonNull []>().set(a);",
            "\t        ^^^^^^^^^^^^^^^^^^",
            "Null constraint mismatch: The type 'String @NonNull[]' is not a valid substitute for the type parameter '@Nullable T'",
            "\tmany(t -> t, t -> t);",
            "\t^^^^^^^^^^^^^^^^^^^^",
            "Type safety: A generic array of Fn<String> is created for a varargs parameter",
            "\tmany(t -> t, t -> t);",
            "\t     ^^^^^^",
            "Contradictory null annotations: function type was inferred as '@NonNull @Nullable String (@NonNull @Nullable String)', but only one of '@NonNull' and '@Nullable' can be effective at any location",
            "\tmany(t -> t, t -> t);",
            "\t             ^^^^^^",
            "Contradictory null annotations: function type was inferred as '@NonNull @Nullable String (@NonNull @Nullable String)', but only one of '@NonNull' and '@Nullable' can be effective at any location",
            "\tone(1, t -> t);",
            "\t       ^^^^^^",
            "Contradictory null annotations: function type was inferred as '@NonNull @Nullable String (@NonNull @Nullable String)', but only one of '@NonNull' and '@Nullable' can be effective at any location",
            "\tl.add(null);",
            "\t      ^^^^",
            "Null type mismatch (type annotations): 'null' is not compatible to the free type variable '? super List'",
            "\tl2.add(null);",
            "\t       ^^^^",
            "Null type mismatch (type annotations): 'null' is not compatible to the free type variable '? extends Entry'",
            "\tl3.add(null);",
            "\t       ^^^^",
            "Null type mismatch (type annotations): 'null' is not compatible to the free type variable '? super String[]'",
        ]
    );
}

#[test]
fn method_references_are_checked_against_the_descriptor_like_ecj() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    assert_eq!(
        type_use_problems(&jdk, "M", METHOD_REFERENCE_DESCRIPTORS),
        [
            "\tBiFunction<Object, @Nullable String, Object> m1 = M::myWalk;",
            "\t                                                  ^^^^^^^^^",
            "Null type mismatch at parameter 2: required '@NonNull String' but provided '@Nullable String' via method descriptor BiFunction<Object,String,Object>.apply(Object, String)",
            "\tBiFunction<Object, @Nullable String[], Object> m2 = M::myWalk;",
            "\t                                                    ^^^^^^^^^",
            "Null type mismatch at parameter 2: required '@NonNull String []' but provided '@Nullable String []' via method descriptor BiFunction<Object,String[],Object>.apply(Object, String[])",
            "\tBiFunction<Object, String[], Object> m3 = M::myWalk;",
            "\t                                          ^^^^^^^^^",
            "Null type safety: parameter 2 provided via method descriptor BiFunction<Object,String[],Object>.apply(Object, String[]) needs unchecked conversion to conform to '@NonNull String []'",
            "\tConsumer<@Nullable Integer> c1 = M::f;",
            "\t                                 ^^^^",
            "Null type mismatch at parameter 1: required 'int' but provided '@Nullable Integer' via method descriptor Consumer<Integer>.accept(Integer)",
            "\tConsumer<Integer> c2 = M::f;",
            "\t                       ^^^^",
            "Null type safety: parameter 1 provided via method descriptor Consumer<Integer>.accept(Integer) needs unchecked conversion to conform to 'int'",
            "\tSup<String> s1 = M::nul;",
            "\t                 ^^^^^^",
            "Null type mismatch at method return type: Method descriptor Sup<String>.get() promises '@NonNull String' but referenced method provides '@Nullable String'",
            "\tSup<String> s2 = M::leg;",
            "\t                 ^^^^^^",
            "Null type safety at method return type: Method descriptor Sup<String>.get() promises '@NonNull String' but referenced method provides 'String'",
            "\tFunction<@Nullable String, String> f1 = M::nn;",
            "\t                                        ^^^^^",
            "Null type mismatch at parameter 1: required '@NonNull String' but provided '@Nullable String' via method descriptor Function<String,String>.apply(String)",
            "\tFunction<String, String> f2 = M::nn;",
            "\t                              ^^^^^",
            "Null type safety: parameter 1 provided via method descriptor Function<String,String>.apply(String) needs unchecked conversion to conform to '@NonNull String'",
            "\tBiFunction<@Nullable M, String, String> f3 = M::inst;",
            "\t                                             ^^^^^^^",
            "Null type mismatch at parameter 'this': required '@NonNull M' but provided '@Nullable M' via method descriptor BiFunction<M,String,String>.apply(M, String)",
            "\tFunction<@Nullable String, M> f4 = M::new;",
            "\t                                   ^^^^^^",
            "Null type mismatch at parameter 1: required '@NonNull String' but provided '@Nullable String' via method descriptor Function<String,M>.apply(String)",
            "\tconsumer(String[]::clone);",
            "\t         ^^^^^^^^^^^^^^^",
            "Null type safety: parameter 'this' provided via method descriptor FI<String>.getArray(String[]) needs unchecked conversion to conform to '@NonNull Object'",
            "\tconsumer2(String[]::clone);",
            "\t          ^^^^^^^^^^^^^^^",
            "Null type safety at method return type: Method descriptor FJ<String>.getArray(String[]) promises '@NonNull String @NonNull[]' but referenced method provides 'String @NonNull[]'",
            "\tFunction<String, @NonNull String> f5 = this::inst;",
            "\t                                       ^^^^^^^^^^",
            "Null type safety at method return type: Method descriptor Function<String,String>.apply(String) promises '@NonNull String' but referenced method provides 'String'",
        ]
    );
}

#[test]
fn binary_members_combine_all_their_null_defaults() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let mut sources = write_annotations(work.path(), "lib", "org.foo", "ElementType.TYPE_USE");
    let files = [
        (
            "lib/org/foo/DefaultLocation.java",
            "package org.foo;\n\npublic enum DefaultLocation {\n    PARAMETER, RETURN_TYPE, \
             FIELD, TYPE_PARAMETER, TYPE_BOUND, TYPE_ARGUMENT, ARRAY_CONTENTS\n}\n",
        ),
        (
            "lib/org/foo/NonNullByDefault.java",
            "package org.foo;\n\npublic @interface NonNullByDefault {\n    \
             DefaultLocation[] value() default { DefaultLocation.PARAMETER };\n}\n",
        ),
        (
            "lib/org/foo/NNBDParam.java",
            "package org.foo;\n\npublic @interface NNBDParam {\n    \
             DefaultLocation[] value() default { DefaultLocation.PARAMETER };\n}\n",
        ),
        (
            "lib/org/foo/NNBDReturn.java",
            "package org.foo;\n\npublic @interface NNBDReturn {\n    \
             DefaultLocation[] value() default { DefaultLocation.RETURN_TYPE };\n}\n",
        ),
        (
            "lib/p/X.java",
            "package p;\n\nimport org.foo.*;\n\npublic abstract class X {\n    @NNBDParam\n    \
             @NNBDReturn\n    public abstract Object m(Object p);\n}\n",
        ),
    ];
    for (path, text) in files {
        write(work.path(), path, text);
        sources.push(path.into());
    }
    write(
        work.path(),
        "src/Y.java",
        "import p.X;\n\npublic class Y extends X {\n    public Object m(Object p) {\n        \
         return p;\n    }\n\n    void use(X x) {\n        x.m(null);\n    }\n}\n",
    );
    write(
        work.path(),
        "p.prefs",
        "org.eclipse.jdt.core.compiler.annotation.nullanalysis=enabled\n\
         org.eclipse.jdt.core.compiler.annotation.nullable=org.foo.Nullable\n\
         org.eclipse.jdt.core.compiler.annotation.nonnull=org.foo.NonNull\n\
         org.eclipse.jdt.core.compiler.annotation.nonnullbydefault=org.foo.NonNullByDefault\n\
         org.eclipse.jdt.core.compiler.annotation.nonnullbydefault.secondary=\
         org.foo.NNBDParam,org.foo.NNBDReturn\n",
    );
    let status = Command::new(jdk.javac())
        .current_dir(work.path())
        .args(["-d", "lib-out"])
        .args(&sources)
        .status()
        .unwrap();
    assert!(status.success());
    assert_eq!(
        ecj_problems(
            &jdk,
            work.path(),
            &["-properties", "p.prefs", "-cp", "lib-out", "src/Y.java"]
        ),
        [
            "\tpublic Object m(Object p) {",
            "\t       ^^^^^^",
            "The return type is incompatible with '@NonNull Object' returned from X.m(Object) (mismatching null constraints)",
            "\tpublic Object m(Object p) {",
            "\t                ^^^^^^",
            "Missing non-null annotation: inherited method from X specifies this parameter as @NonNull",
            "\tx.m(null);",
            "\t    ^^^^",
            "Null type mismatch: required '@NonNull Object' but the provided value is null",
        ]
    );
}

#[test]
fn method_references_capture_wildcards_and_pick_varargs_like_ecj() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    assert_eq!(
        type_use_problems(&jdk, "V", METHOD_REFERENCE_SHAPES),
        [
            "\tFv v = Foo::m;",
            "\t       ^^^^^^",
            "Null type safety: parameter 'this' provided via method descriptor Fv.m(Foo, String[]) needs unchecked conversion to conform to '@NonNull Foo'",
            "\t<E extends List<String>> void w() { Function<@Nullable E, Object> h = E::size; }",
            "\t                                                                      ^^^^^^^",
            "Null type mismatch at parameter 'this': required '@NonNull List<String>' but provided '@Nullable E extends List<String>' via method descriptor Function<E,Object>.apply(E)",
        ]
    );
}

#[test]
fn bare_array_initializers_take_the_variable_type_like_ecj() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    assert_eq!(
        type_use_problems(&jdk, "A", BARE_ARRAY_INITIALIZERS),
        [
            "\tpublic Integer[] x1 = { 1, 2, 3, null };",
            "\t                                 ^^^^",
            "Null type mismatch: required '@NonNull Integer' but the provided value is null",
            "\tpublic Integer[][] x5 = { { 1, null }, null };",
            "\t                               ^^^^",
            "Null type mismatch: required '@NonNull Integer' but the provided value is null",
            "\tpublic Integer[][] x5 = { { 1, null }, null };",
            "\t                                       ^^^^",
            "Null type mismatch: required '@NonNull Integer @NonNull[]' but the provided value is null",
            "\tInteger[] l1 = { 1, null };",
            "\t               ^^^^^^^^^^^",
            "Null type safety (type annotations): The expression of type 'Integer[]' needs unchecked conversion to conform to '@NonNull Integer []'",
            "\tl1 = new Integer[] { null };",
            "\t                     ^^^^",
            "Null type mismatch: required '@NonNull Integer' but the provided value is null",
            "\tpublic Integer[] x3 = new Integer[] { 1, 2, 3, null };",
            "\t                                               ^^^^",
            "Null type mismatch: required '@NonNull Integer' but the provided value is null",
        ]
    );
}

#[test]
fn method_references_substitute_their_receiver_before_checking() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    assert_eq!(
        type_use_problems(&jdk, "Q", METHOD_REFERENCE_RECEIVERS),
        [
            "\tvoid m(T... xs) {}",
            "\t            ^^",
            "Type safety: Potential heap pollution via varargs parameter xs",
            "\tGen.take(String::length, \"x\");",
            "\t         ^^^^^^^^^^^^^^",
            "Null type safety: parameter 'this' provided via method descriptor Function<String,Integer>.apply(String) needs unchecked conversion to conform to '@NonNull String'",
            "\tAB ab = Q::accn;",
            "\t        ^^^^^^^",
            "Null type mismatch at parameter 1: required '@NonNull String' but provided '@Nullable String' via method descriptor A2.f(String)",
        ]
    );
}

#[test]
fn bound_method_references_keep_their_receiver_nullness() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    assert_eq!(
        type_use_problems(&jdk, "S", BOUND_METHOD_REFERENCES),
        [
            "\tSupplier<@NonNull String> m = b::maybe;",
            "\t                              ^^^^^^^^",
            "Null type mismatch at method return type: Method descriptor Supplier<String>.get() promises '@NonNull String' but referenced method provides '@Nullable String'",
            "\tSupplier<@NonNull String> r = raw::get;",
            "\t                              ^^^^^^^^",
            "Null type safety at method return type: Method descriptor Supplier<String>.get() promises '@NonNull String' but referenced method provides 'String'",
        ]
    );
}

#[test]
fn method_references_are_checked_in_casts_conditionals_and_dead_code() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    assert_eq!(
        type_use_problems(&jdk, "P", METHOD_REFERENCES_EVERYWHERE),
        [
            "\tif (b) return b ? P::nul : () -> \"\";",
            "\t                  ^^^^^^",
            "Null type mismatch at method return type: Method descriptor Supplier<String>.get() promises '@NonNull String' but referenced method provides '@Nullable String'",
            "\treturn P::nul;",
            "\t       ^^^^^^",
            "Null type mismatch at method return type: Method descriptor Supplier<String>.get() promises '@NonNull String' but referenced method provides '@Nullable String'",
            "\tSupplier<@NonNull String> s = b ? P::nul : P::nul;",
            "\t                                  ^^^^^^",
            "Null type mismatch at method return type: Method descriptor Supplier<String>.get() promises '@NonNull String' but referenced method provides '@Nullable String'",
            "\tSupplier<@NonNull String> s = b ? P::nul : P::nul;",
            "\t                                           ^^^^^^",
            "Null type mismatch at method return type: Method descriptor Supplier<String>.get() promises '@NonNull String' but referenced method provides '@Nullable String'",
            "\tObject o = (Supplier<@NonNull String>) P::nul;",
            "\t                                       ^^^^^^",
            "Null type mismatch at method return type: Method descriptor Supplier<String>.get() promises '@NonNull String' but referenced method provides '@Nullable String'",
            "\tif (false) { Supplier<@NonNull String> d = P::nul; }",
            "\t                                           ^^^^^^",
            "Null type mismatch at method return type: Method descriptor Supplier<String>.get() promises '@NonNull String' but referenced method provides '@Nullable String'",
            "\tSupplier<@NonNull String> w = switch (k) { case 1 -> P::nul; default -> { yield P::nul; } };",
            "\t                                                     ^^^^^^",
            "Null type mismatch at method return type: Method descriptor Supplier<String>.get() promises '@NonNull String' but referenced method provides '@Nullable String'",
            "\tSupplier<@NonNull String> w = switch (k) { case 1 -> P::nul; default -> { yield P::nul; } };",
            "\t                                                                                ^^^^^^",
            "Null type mismatch at method return type: Method descriptor Supplier<String>.get() promises '@NonNull String' but referenced method provides '@Nullable String'",
            "\ts = (b ? P::nul : (P::nul));",
            "\t         ^^^^^^",
            "Null type mismatch at method return type: Method descriptor Supplier<String>.get() promises '@NonNull String' but referenced method provides '@Nullable String'",
            "\ts = (b ? P::nul : (P::nul));",
            "\t                  ^^^^^^^^",
            "Null type mismatch at method return type: Method descriptor Supplier<String>.get() promises '@NonNull String' but referenced method provides '@Nullable String'",
            "\tSupplier<@NonNull String> d = P::nul;",
            "\t                              ^^^^^^",
            "Null type mismatch at method return type: Method descriptor Supplier<String>.get() promises '@NonNull String' but referenced method provides '@Nullable String'",
            "\tz(P::nul);",
            "\t  ^^^^^^",
            "Null type mismatch at method return type: Method descriptor Supplier<String>.get() promises '@NonNull String' but referenced method provides '@Nullable String'",
            "\te = P::nul;",
            "\t    ^^^^^^",
            "Null type mismatch at method return type: Method descriptor Supplier<String>.get() promises '@NonNull String' but referenced method provides '@Nullable String'",
        ]
    );
}

#[test]
fn method_references_to_object_methods_and_arrays_follow_ecj() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    assert_eq!(
        type_use_problems(&jdk, "W", METHOD_REFERENCES_TO_OBJECT_AND_ARRAYS),
        [
            "\tvoid t(Foo foo, List raw, @NonNull String @NonNull[] arr) {",
            "\t                ^^^^",
            "List is a raw type. References to generic type List<E> should be parameterized",
            "\tFunction<Foo, @NonNull Class<?>> s2 = Foo::getClass;",
            "\t                                      ^^^^^^^^^^^^^",
            "Null type safety: parameter 'this' provided via method descriptor Function<Foo,Class<?>>.apply(Foo) needs unchecked conversion to conform to '@NonNull Object'",
            "\tSupplier<@NonNull String> s3 = foo::toString;",
            "\t                               ^^^^^^^^^^^^^",
            "Null type safety at method return type: Method descriptor Supplier<String>.get() promises '@NonNull String' but referenced method provides 'String'",
            "\tToIntFunction<Foo> s4 = Foo::hashCode;",
            "\t                        ^^^^^^^^^^^^^",
            "Null type safety: parameter 'this' provided via method descriptor ToIntFunction<Foo>.applyAsInt(Foo) needs unchecked conversion to conform to '@NonNull Object'",
            "\tBiPredicate<Foo, Object> s5 = Foo::equals;",
            "\t                              ^^^^^^^^^^^",
            "Null type safety: parameter 'this' provided via method descriptor BiPredicate<Foo,Object>.test(Foo, Object) needs unchecked conversion to conform to '@NonNull Object'",
            "\tFunction<@NonNull Foo, @NonNull String> s6 = Foo::toString;",
            "\t                                             ^^^^^^^^^^^^^",
            "Null type safety at method return type: Method descriptor Function<Foo,String>.apply(Foo) promises '@NonNull String' but referenced method provides 'String'",
            "\tArrFn2 a2 = Object[]::clone;",
            "\t            ^^^^^^^^^^^^^^^",
            "Null type safety: parameter 'this' provided via method descriptor ArrFn2.f(String[]) needs unchecked conversion to conform to '@NonNull Object'",
            "\tArrFn3 a3 = Object[]::clone;",
            "\t            ^^^^^^^^^^^^^^^",
            "Null type safety: parameter 'this' provided via method descriptor ArrFn3.f(String[]) needs unchecked conversion to conform to '@NonNull Object'",
            "\tSupplier<String @NonNull[]> a4 = arr::clone;",
            "\t                                 ^^^^^^^^^^",
            "Null type safety at method return type: Method descriptor Supplier<String[]>.get() promises 'String @NonNull[]' but referenced method provides '@NonNull String @NonNull[]'",
            "\tFunction<List, @NonNull Object> r2 = List::isEmpty;",
            "\t         ^^^^",
            "List is a raw type. References to generic type List<E> should be parameterized",
            "\tFunction<List, @NonNull Object> r2 = List::isEmpty;",
            "\t                                     ^^^^^^^^^^^^^",
            "Null type safety: parameter 'this' provided via method descriptor Function<List,Object>.apply(List) needs unchecked conversion to conform to '@NonNull List'",
            "\tSupplier<@NonNull String> sp1 = super::sm;",
            "\t                                ^^^^^^^^^",
            "Null type mismatch at method return type: Method descriptor Supplier<String>.get() promises '@NonNull String' but referenced method provides '@Nullable String'",
            "\tSupplier<@NonNull String> sp2 = super::lm;",
            "\t                                ^^^^^^^^^",
            "Null type safety at method return type: Method descriptor Supplier<String>.get() promises '@NonNull String' but referenced method provides 'String'",
            "\tSupplier<@NonNull String> th1 = this::sm;",
            "\t                                ^^^^^^^^",
            "Null type mismatch at method return type: Method descriptor Supplier<String>.get() promises '@NonNull String' but referenced method provides '@Nullable String'",
            "\t<E extends List<String>> void v2() { Function<E, Object> h = E::size; }",
            "\t                                                             ^^^^^^^",
            "Null type safety: parameter 'this' provided via method descriptor Function<E,Object>.apply(E) needs unchecked conversion to conform to '@NonNull List<String>'",
        ]
    );
}

#[test]
fn method_references_through_type_variables_and_inner_classes_follow_ecj() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    assert_eq!(
        type_use_problems(&jdk, "W2", METHOD_REFERENCES_TO_VARIABLES_AND_INNER_CLASSES),
        [
            "\tFunction<@Nullable String, Inner> f = Inner::new;",
            "\t                                      ^^^^^^^^^^",
            "Null type mismatch at parameter 1: required '@NonNull String' but provided '@Nullable String' via method descriptor Function<String,Outer.Inner>.apply(String)",
            "\tRunnable r = new Runnable() { public void run() { Supplier<@NonNull String> s = this::toString; } };",
            "\t                                                                                ^^^^^^^^^^^^^^",
            "Null type safety at method return type: Method descriptor Supplier<String>.get() promises '@NonNull String' but referenced method provides 'String'",
            "\tSupplier<@NonNull String> s2 = nt::toString;",
            "\t                               ^^^^^^^^^^^^",
            "Null type safety at method return type: Method descriptor Supplier<String>.get() promises '@NonNull String' but referenced method provides 'String'",
            "\tFunction<T, @NonNull String> f = T::toString;",
            "\t                                 ^^^^^^^^^^^",
            "Null type safety: parameter 'this' provided via method descriptor Function<T,String>.apply(T) needs unchecked conversion to conform to '@NonNull Object'",
            "\tFunction<T, @NonNull String> f = T::toString;",
            "\t                                 ^^^^^^^^^^^",
            "Null type safety at method return type: Method descriptor Function<T,String>.apply(T) promises '@NonNull String' but referenced method provides 'String'",
            "\tSupplier<@NonNull String> s = x::d;",
            "\t                              ^^^^",
            "Null type mismatch at method return type: Method descriptor Supplier<String>.get() promises '@NonNull String' but referenced method provides '@Nullable String'",
            "\tFunction<Dflt, @NonNull String> f = Dflt::e;",
            "\t                                    ^^^^^^^",
            "Null type safety: parameter 'this' provided via method descriptor Function<Dflt,String>.apply(Dflt) needs unchecked conversion to conform to '@NonNull Dflt'",
            "\tFunction<Dflt, @NonNull String> f = Dflt::e;",
            "\t                                    ^^^^^^^",
            "Null type safety at method return type: Method descriptor Function<Dflt,String>.apply(Dflt) promises '@NonNull String' but referenced method provides 'String'",
            "\tArrN b = String[]::clone;",
            "\t         ^^^^^^^^^^^^^^^",
            "Null type safety at method return type: Method descriptor ArrN.f(String[]) promises '@NonNull String @NonNull[]' but referenced method provides 'String @NonNull[]'",
        ]
    );
}

#[test]
fn inner_class_constructor_arguments_skip_the_enclosing_instance() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    assert_eq!(
        type_use_problems(&jdk, "Outer", INNER_CLASS_CONSTRUCTOR_ARGUMENTS),
        [
            "\tBar a(Foo foo) { return new Bar(id(foo.get())); }",
            "\t                                ^^^^^^^^^^^^^",
            "Null type safety (type annotations): The expression of type 'String' needs unchecked conversion to conform to '@NonNull String'",
            "\tBar b(Foo foo) { return new Bar(id(foo.get()), \"x\", \"y\"); }",
            "\t                                ^^^^^^^^^^^^^",
            "Null type safety (type annotations): The expression of type 'String' needs unchecked conversion to conform to '@NonNull String'",
            "\tnew Inner2().new Deep(id(x));",
            "\t                      ^^^^^",
            "Null type safety (type annotations): The expression of type 'String' needs unchecked conversion to conform to '@NonNull String'",
        ]
    );
}

#[test]
fn unbound_receivers_of_member_types_annotate_the_simple_name_like_ecj() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    assert_eq!(
        type_use_problems(&jdk, "M", MEMBER_TYPE_RECEIVERS),
        [
            "\tFunction<Map.Entry<String, String>, String> f = Map.Entry::getKey;",
            "\t                                                ^^^^^^^^^^^^^^^^^",
            "Null type safety: parameter 'this' provided via method descriptor Function<Map.Entry<String,String>,String>.apply(Map.Entry<String,String>) needs unchecked conversion to conform to 'Map.@NonNull Entry<String,String>'",
            "\tFunction<Map.Entry, Object> g = Map.Entry::getValue;",
            "\t         ^^^^^^^^^",
            "Map.Entry is a raw type. References to generic type Map.Entry<K,V> should be parameterized",
            "\tFunction<Map.Entry, Object> g = Map.Entry::getValue;",
            "\t                                ^^^^^^^^^^^^^^^^^^^",
            "Null type safety: parameter 'this' provided via method descriptor Function<Map.Entry,Object>.apply(Map.Entry) needs unchecked conversion to conform to 'Map.@NonNull Entry'",
            "\tFunction<List<String>, Object> h = List::size;",
            "\t                                   ^^^^^^^^^^",
            "Null type safety: parameter 'this' provided via method descriptor Function<List<String>,Object>.apply(List<String>) needs unchecked conversion to conform to '@NonNull List<String>'",
            "\tFunction<Object, String> i = Object::toString;",
            "\t                             ^^^^^^^^^^^^^^^^",
            "Null type safety: parameter 'this' provided via method descriptor Function<Object,String>.apply(Object) needs unchecked conversion to conform to '@NonNull Object'",
            "\t<E extends List<String>> void v() { Function<E, Object> h = E::size; }",
            "\t                                                            ^^^^^^^",
            "Null type safety: parameter 'this' provided via method descriptor Function<E,Object>.apply(E) needs unchecked conversion to conform to '@NonNull List<String>'",
        ]
    );
}

#[test]
fn inherited_members_take_the_annotated_supertype_arguments_like_ecj() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    assert_eq!(
        type_use_problems(&jdk, "Y", INHERITED_MEMBERS_THROUGH_SUPER),
        [
            "\tclass Sup<S> { S pick() { return null; } @Nullable S f; S g; }",
            "\t                                 ^^^^",
            "Null type mismatch (type annotations): 'null' is not compatible to the free type variable 'S'",
            "\tclass Sup<S> { S pick() { return null; } @Nullable S f; S g; }",
            "\t                                                          ^",
            "The field g may not have been initialized, whereas its type 'S' is a free type variable that may represent a '@NonNull' type",
            "\t@NonNull Q c() { return super.f; }",
            "\t                        ^^^^^^^",
            "Null type mismatch (type annotations): required '@NonNull Q' but this expression has type '@Nullable Q'",
            "\t@NonNull String e() { return super.g; }",
            "\t                             ^^^^^^^",
            "Null type mismatch (type annotations): required '@NonNull String' but this expression has type '@Nullable String'",
            "\tObject o = new Sup<@Nullable String>() { @NonNull String k() { return super.g; } };",
            "\t                                                                      ^^^^^^^",
            "Null type mismatch (type annotations): required '@NonNull String' but this expression has type '@Nullable String'",
        ]
    );
}

#[test]
fn overriding_methods_keep_the_null_constraints_of_type_variables() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    assert_eq!(
        type_use_problems(&jdk, "R", REDEFINED_TYPE_VARIABLE_BOUNDS),
        [
            "\t@Override <T extends List<@Nullable String>> void pick(T list) {}",
            "\t           ^",
            "Cannot redefine null constraints of type variable 'T extends List<@NonNull String>' declared in 'Super<String>.pick(T)'",
            "\t@Override <T extends List<String>> void c(T t) {}",
            "\t           ^",
            "Cannot redefine null constraints of type variable 'T extends List<@NonNull String>' declared in 'Super<String>.c(T)'",
            "\t@Override <T extends Number & Comparable<@Nullable T>> void d(T t) {}",
            "\t           ^",
            "Cannot redefine null constraints of type variable 'T extends Number & Comparable<@NonNull T extends Number & Comparable<@NonNull T>>' declared in 'Super<String>.d(T)'",
            "\t@Override <@Nullable T> void e(T t) {}",
            "\t                     ^",
            "Cannot redefine null constraints of type variable 'T' declared in 'Super<String>.e(T)'",
        ]
    );
}

#[test]
fn inferred_type_variable_arguments_are_checked_against_bounds_like_ecj() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    assert_eq!(
        type_use_problems(&jdk, "I", INFERRED_TYPE_VARIABLE_ARGUMENTS),
        [
            "\t<U extends List<@Nullable String>> void a(U u, C c) { nn(u); nn(c); }",
            "\t                                                      ^^^^^",
            "Null constraint mismatch: The type 'U extends List<@Nullable String>' is not a valid substitute for the type parameter 'T extends List<@NonNull String>'",
            "\t<U extends List<@Nullable String>> void a(U u, C c) { nn(u); nn(c); }",
            "\t                                                             ^^^^^",
            "Null constraint mismatch: The type 'C extends List<@Nullable String>' is not a valid substitute for the type parameter 'T extends List<@NonNull String>'",
            "\t<U extends List<String>> void c(U u) { nn(u); }",
            "\t                                       ^^^^^",
            "Null constraint mismatch: The type 'U extends List<String>' is not a valid substitute for the type parameter 'T extends List<@NonNull String>'",
            "\t<U> void d(U u, @NonNull U nu) { nobj(u); nobj(nu); nlobj(u); any(u); decl(u); decl(nu); }",
            "\t                                      ^",
            "Null type safety: required '@NonNull' but this expression has type 'U', a free type variable that may represent a '@Nullable' type",
            "\t<U> void d(U u, @NonNull U nu) { nobj(u); nobj(nu); nlobj(u); any(u); decl(u); decl(nu); }",
            "\t                                                                           ^",
            "Null type safety: required '@NonNull' but this expression has type 'U', a free type variable that may represent a '@Nullable' type",
            "\t<U extends List<@Nullable String>> void i(U u) { I.<U>nn(u); }",
            "\t                                                    ^",
            "Null constraint mismatch: The type 'U extends List<@Nullable String>' is not a valid substitute for the type parameter 'T extends List<@NonNull String>'",
        ]
    );
}

#[test]
fn inherited_members_of_inner_classes_take_the_enclosing_type_arguments_like_ecj() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    assert_eq!(
        type_use_problems(&jdk, "N", ENCLOSING_TYPE_ARGUMENTS),
        [
            "\tX fx;",
            "\t  ^^",
            "The field fx may not have been initialized, whereas its type 'X' is a free type variable that may represent a '@NonNull' type",
            "\tSystem.out.print(idX(null));",
            "\t                     ^^^^",
            "Null type mismatch: required '@NonNull Object' but the provided value is null",
            "\tSystem.out.print(this.idX(null));",
            "\t                          ^^^^",
            "Null type mismatch: required '@NonNull Object' but the provided value is null",
            "\tObject o = super.idX(null);",
            "\t                     ^^^^",
            "Null type mismatch: required '@NonNull Object' but the provided value is null",
            "\treturn idY(null);",
            "\t       ^^^^^^^^^",
            "Null type mismatch (type annotations): required '@NonNull Object' but this expression has type '@Nullable String'",
            "\tvoid k() { J.this.idX(null); idX(null); }",
            "\t                      ^^^^",
            "Null type mismatch: required '@NonNull Object' but the provided value is null",
            "\tvoid k() { J.this.idX(null); idX(null); }",
            "\t                                 ^^^^",
            "Null type mismatch: required '@NonNull Object' but the provided value is null",
        ]
    );
}

#[test]
fn switch_expression_arguments_check_each_result_like_ecj() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    assert_eq!(
        type_use_problems(&jdk, "SwitchArgs", SWITCH_EXPRESSION_ARGUMENTS),
        [
            "\tm(this::n2); m(() -> n2()); m(switch(i) {",
            "\t  ^^^^^^^^",
            "Null type safety at method return type: Method descriptor Supplier<IN2>.get() promises '@NonNull IN2' but referenced method provides 'IN2'",
            "\tm(this::n2); m(() -> n2()); m(switch(i) {",
            "\t                     ^^^^",
            "Null type safety (type annotations): The expression of type 'IN2' needs unchecked conversion to conform to '@NonNull IN2'",
            "\tcase 3 -> null;",
            "\t          ^^^^",
            "Null type mismatch: required '@NonNull Supplier<@NonNull IN0>' but the provided value is null",
            "\tcase 4 -> () -> n2();",
            "\t                ^^^^",
            "Null type safety (type annotations): The expression of type 'IN2' needs unchecked conversion to conform to '@NonNull IN0'",
            "\tdefault -> this::n2; });",
            "\t           ^^^^^^^^",
            "Null type safety at method return type: Method descriptor Supplier<IN0>.get() promises '@NonNull IN0' but referenced method provides 'IN2'",
        ]
    );
}

#[test]
fn nested_poly_inferred_bounds_are_checked_only_at_final_inference_like_ecj() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    assert_eq!(
        type_use_problems(&jdk, "P1", NESTED_POLY_INFERRED_BOUNDS),
        [
            "\t<U extends List<@Nullable String>> void b(U u) { Object o = nn(u); }",
            "\t                                                            ^^^^^",
            "Null constraint mismatch: The type 'U extends List<@Nullable String>' is not a valid substitute for the type parameter 'T extends List<@NonNull String>'",
        ]
    );
}

#[test]
fn type_variable_constraints_are_not_checked_through_raw_supertypes_like_ecj() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    assert_eq!(
        type_use_problems(&jdk, "P2", RAW_SUPER_TYPE_VARIABLE_CONSTRAINTS),
        [
            "\tpublic class P2 extends RawSuper {",
            "\t                        ^^^^^^^^",
            "RawSuper is a raw type. References to generic type RawSuper<S> should be parameterized",
            "\t@Override <T extends List<@Nullable String>> void c(T t) {}",
            "\t                                                  ^^^^^^",
            "Name clash: The method c(T) of type P2 has the same erasure as c(List) of type RawSuper but does not override it",
            "\t@Override <T extends List<@Nullable String>> void c(T t) {}",
            "\t                                                  ^^^^^^",
            "The method c(T) of type P2 must override or implement a supertype method",
        ]
    );
}

#[test]
fn inferred_bounds_follow_type_variable_bound_chains_like_ecj() {
    let Some(jdk) = jdk::latest() else {
        assert!(std::env::var_os("CI").is_none(), "no JDK found on CI");
        return;
    };
    assert_eq!(
        type_use_problems(&jdk, "P3", CHAINED_TYPE_VARIABLE_BOUNDS),
        [
            "\t<V extends List<@Nullable String>, U extends V> void m(U u) { Object o = nn(u); }",
            "\t                                                                         ^^^^^",
            "Null constraint mismatch: The type 'U extends V extends List<@Nullable String>' is not a valid substitute for the type parameter 'T extends List<@NonNull String>'",
        ]
    );
}
