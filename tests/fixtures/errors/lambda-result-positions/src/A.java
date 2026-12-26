import java.util.*;
import java.util.function.*;
class A {
  static int i(String s) { return 1; } int f; int[] g;
  static void p(Predicate<String> p) { } static <T> void q(Function<T, String> p, T t) { } static <T> void r(Predicate<T> p, T t) { }
  void m(List<String> l, A a, int[] v) {
    p(s -> s.length()); p(s -> i(s)); p(s -> (s.length())); p(s -> s + 1); p(s -> a.f); p(s -> a.g[0]); p(s -> v[0]); p(s -> new A()); p(s -> 1); p(s -> s); p(s -> -1); p(s -> (Integer) 1); p(s -> { return s.length(); }); p(s -> a.f++); p(s -> a.f = 1); p(s -> true ? 1 : false); p(s -> { return i(s); }); p(s -> A.this.f);
    l.stream().filter(s -> s.length()); l.stream().filter(s -> i(s)); l.stream().filter(s -> s.trim().length() + 1); l.stream().filter(s -> { return s.length(); }); l.stream().anyMatch(s -> s.trim().length());
    q(s -> s.length(), "a"); r(s -> s.length(), "a"); q((String s) -> s.length(), "a"); q(s -> s.length() + 1, "a"); q((String s) -> { return s.length(); }, "a");
    Predicate<String> z = s -> s.length(); Predicate<String> y = s -> { return s.length(); }; Function<String, String> w = s -> s.length();
    l.sort((c, d) -> c.equals(d)); l.forEach(s -> s.foo()); l.removeIf(s -> s.length()); l.stream().map(s -> s.length()).filter(k -> k.intValue()); l.stream().mapToInt(s -> s.trim()).sum(); l.stream().sorted((c, d) -> c.equals(d));
    Optional.of("a").filter(s -> s.length()); new Thread(() -> i("a")); new TreeSet<String>((c, d) -> c.isEmpty()); l.stream().reduce("", (c, d) -> c.length()); Collections.sort(l, (c, d) -> c.equals(d));
  }
}
class B { static void f(Function<String, Function<String, String>> f) { } static void g(Supplier<Supplier<String>> f) { } static void h(Function<String, Integer> f) { } static <T> T k(T a, List<T> b) { return a; }
  void m(boolean b, String s, int i) { f(x -> y -> x.length()); g(() -> () -> s.length()); g(() -> { return () -> { return s.length(); }; }); h(x -> b ? x.trim() : 1); h(x -> b ? (x.trim()) : x.trim()); h(b ? x -> x.trim() : null);
    h(x -> switch (i) { case 1 -> x.trim(); default -> 1; }); f(x -> x.length()); h(x -> k(x, null)); h(x -> k(1, List.of("a"))); f(x -> String::length); h(x -> h(x)); h(x -> { h(y -> y.trim()); return 1; }); g(() -> k(s, null)); } }
class C { static void h(Integer i) { } static <T extends Number> void n(T t) { } static void o(Integer i) { } static void o(Long i) { } static void c(char c) { }
  void m(int i, boolean b, String s) { h(switch (i) { case 1 -> s.trim(); default -> 1; }); h(switch (i) { case 1 -> { yield (s.trim()); } default -> 1; }); h(b ? (s.trim()) : 1); n(switch (i) { case 1 -> s; default -> 1; });
   o(switch (i) { case 1 -> s; default -> 1; }); o(b ? s : 1); h(b ? switch (i) { case 1 -> s.trim(); default -> 2; } : 1); h(switch (i) { case 1 -> b ? s : 1; default -> 2; }); } }
