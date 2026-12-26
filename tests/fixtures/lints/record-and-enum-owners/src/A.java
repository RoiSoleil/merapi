import java.util.*;
class A {
  record G<T>(T v, List<T> l) { void m(List<T> q) { } static <U> void s(List<U> q) { } }
  enum N { X; void m(List<String> l) { } }
  interface I { void m(List<String> l); static void s(List<String> l) { } }
  @interface Q { }
  static class K<T> { K(List<T> l) { } void m(List<T> l) { } }
  void f(List raw, G<String> g, N n, I i) {
    new G<>("a", raw); new G<String>("a", raw); g.m(raw); G.s(raw); n.m(raw); i.m(raw); I.s(raw); new K<>(raw); new K<String>(raw).m(raw);
    java.util.function.Function<List, G<String>> h = x -> new G<>("", x);
  }
}
