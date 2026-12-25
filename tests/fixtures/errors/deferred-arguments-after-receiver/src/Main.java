import java.util.*;
import java.util.function.*;
import java.util.stream.*;
class Main {
  static <K> K one(Function<? super K, String> f) { return null; }
  static <K> List<K> li(Function<? super K, String> f) { return null; }
  static <K> List<K> l2(K k, Function<? super K, String> f) { return null; }
  void a() { miss.f(li(p -> p.n())); }
  void b() { miss.collect(Collectors.toMap(p -> p.n(), p -> p.a())); }
  void c() { miss.f(one(p -> p.n()), nope); }
  void d() { miss.f(new ArrayList<>(nope)); }
  void e() { miss.f(new ArrayList<>(li(p -> p.n()))); }
  void f(boolean b) { miss.f(b ? li(p -> p.n()) : null); }
  void g() { miss.f((li(p -> p.n()))); }
  void h() { miss.f(l2("a", p -> p.n())); }
  void i() { int x = 1; x.f(li(p -> p.n())); }
  void j() { null.f(li(p -> p.n())); }
  void k(String s) { s.q.f(li(p -> p.n()), s.zz); }
  void l() { miss.f(li(String::nope), li(nope)); }
  void m() { miss.f(li(p -> { return p.n(); }), x -> x.y()); }
  void o(int i) { miss.f(switch (i) { default -> li(p -> p.n()); }); }
  void p() { miss.f(li(p -> "a"), new Object().foo(), new HashMap<>(1, "a")); }
  void q() { miss.g().f(li(p -> p.n())).h(li(p -> p.m())); }
}
