import java.util.function.*; import java.util.*; class X<Z> { X() { } <W> X(W w) { } static <T> void acc(Supplier<T> s) { } static <T> void acc(Runnable s) { } static <T> void acd(Supplier<T> s) { } static void acd(Runnable s) { } static <T> void f(Function<String, T> s) { } static void f(Consumer<String> s) { } static <T> T g(Function<T, T> f) { return null; } static X mk() { return null; } static <Q> X mq() { return null; } static <Q> Q id(Q q) { return q; } static <Q extends Number> List<Q> li() { return null; } static <Q> void v() { } static <Q> void va(Q... q) { } <Q> Q in(Q q) { return q; } static <Q> int pr(Q q) { return 1; } static void h(ToIntFunction<String> t) { } static void h(Function<String, Integer> t) { } static <A, B> A ab(B b) { return null; }
void c0() { acc(X::<String>mq); }
void c1() { acd(X::<String>mq); }
void c2() { acc(X::mq); }
void c3() { acc(X::mk); }
void c4() { acc(X::<Integer>li); }
void c7() { f(X::<String>id); }
void c8() { f(X::<Object>id); }
void c10() { f(X::id); }
void c11() { String s = g(X::<String>id); }
void c14() { f(new X<String>()::<String>in); }
void c15() { h(X::<String>pr); }
void c16() { h(X::pr); }
void c17() { f(X::<Integer, String>ab); }
void c21() { f(X<String>::<String>new); }
void c25() { List<String> l = null; l.stream().map(X::<String>id).map(X::<Integer, String>ab).forEach(x -> { int j = x; }); }
}
