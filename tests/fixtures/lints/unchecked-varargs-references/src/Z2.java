import java.util.*; import java.util.function.*;
class Z2<T> {
 static <Q> String a(Q... q) { return null; } static <Q> String b(List<Q>... q) { return null; } static String c(List<String>... q) { return null; } static String e(String... q) { return null; } static String f(List<?>... q) { return null; } @SafeVarargs static <Q> String g(Q... q) { return null; }
 String h(T... t) { return null; } <Q> String k(Q x, Q... t) { return null; } static class K<U> { U u; <Q> String k(Q q, Q... t) { return null; } String p(U u) { return null; } String n() { return null; } static String st(List<String> l) { return null; } <Q> K(String s, Q... q) { } K(int a, U... q) { } K(boolean b, int c, String... q) { } String nn(U... u) { return null; } }
 static class V { V(List<String>... l) { } V(int i, T2... t) { } @SafeVarargs V(long l, List<String>... x) { } } interface T2 { }
 void m(Z2<T> z, Z2 raw, K rk) {
  Function<List<String>, String> f1 = Z2::a; Function<List<String>, String> f2 = Z2::b; Function<List<String>, String> f3 = Z2::c; Function<String, String> f4 = Z2::e; Function<List<String>, String> f5 = Z2::f; Function<List<String>, String> f6 = Z2::g;
  Function<T, String> f7 = z::h; Function<String, String> f8 = raw::h; Function<String, String> f9 = rk::k; Function<String, String> g1 = rk::p; Supplier<String> g2 = rk::n; Function<List, String> g3 = K::st;
  Function<String, String> g4 = new K(1)::k; Function<String, K<String>> h1 = K::new; BiFunction<String, List<String>, K<String>> h2 = K<String>::new; BiFunction<String, List<String>, K> h3 = K::new; Function<Integer, K<List<String>>> h4 = K<List<String>>::new; Function<Integer, K<List<String>>> h0 = K::new; Function<List<String>[], String> h5 = Z2::c; Function<K, String> h6 = K::n; BiFunction<K, String, String> h7 = K::p; BiFunction<K<String>, String, String> h8 = K::p; BiFunction<K, String, String> h9 = K::nn;
  Supplier<String> i1 = Z2::<List<String>>a; Supplier<String> i2 = Z2::a;
 }
 void n(K rk) {
  new V() { }; new V(1) { }; new V(1L) { }; new V(List.of("a")) { }; new K<String>("a") { }; new K<>("a") { }; new K<>(1, "s") { }; new K<String>(1, "a") { }; new K(1, "a") { }; new K<String>(true, 2, "a") { }; new K<List<String>>(1) { }; new K<>(1, List.of("s")) { };
  @SuppressWarnings("unchecked") Object o = new V() { };
 }
}
enum E2 { A { }, B(1) { }, C(List.of("a")), D(List.of("a")) { }; E2(List<String>... l) { } E2(int i) { } }
