import java.util.*; import java.util.function.*; import java.util.stream.*;
class Main {
  static <K> K one(Function<? super K, String> f) { return null; }
  static <K> List<K> li(Function<? super K, String> f) { return null; }
  static void ok(String s) {} static void two(String s) {} static void two(int i, int j) {}
  Main(String s) {}
  void a() { nope(li(p -> p.n())); }
  void b() { new Miss(li(p -> p.n())); }
  void c() { li(li(p -> p.n())); }
  void d(String s) { s.nope(li(p -> p.n())); }
  void e() { ok(li(p -> p.n())); }
  void f() { ok("a", li(p -> p.n())); }
  void g() { two(li(p -> p.n())); }
  void h() { new Main(li(p -> p.n())); }
  void i() { new Main("a", li(p -> p.n())); }
  void j() { nope(new ArrayList<>(li(p -> p.n()))); }
  void k(boolean b) { nope(b ? li(p -> p.n()) : null); }
  void l() { nope(li(p -> p.n()), q -> q.m()); }
  void m() { new Miss(li(p -> p.n()), q -> q.m(), zz); }
  void n() { this.nope(li(li(p -> p.n()))); }
  void p() { nope((li(p -> p.n()))); }
  void q(int i) { nope(switch (i) { default -> li(p -> p.n()); }); }
  void r() { nope(li(String::nope)); }
  void s() { li(one(p -> p.n())); }
  void t() { Collections.sort(li(p -> p.n()), nope); }
  void u() { nope(li(p -> "a")); }
  void v() { nope(new ArrayList<>(zz)); }
  void w() { nope(ok(zz)); }
  void ob() { new Miss(p -> p.n(), li(p -> zz)); }
  void od(List<String> l) { ok(l.stream().map(x -> x.length()).toList()); }
  void oe(List<String> l) { nope(l.stream().map(x -> x.length()).collect(Collectors.toList())); }
  void of(List<String> l) { nope(l.stream().map(x -> x.nope()).collect(Collectors.toMap(k -> k, k -> k.zz()))); }
  void og() { ok(num("a")); }
  void oh() { nope(num("a")); }
  void oi() { ok(new ArrayList<>("a", 1)); }
  void oj() { nope(new ArrayList<>("a", 1), num(li(p -> p.n()))); }
  void ol() { two(li(p -> { int z = "a"; return p.n(); })); }
  void om() { two(li(new Function<Object, String>() { public String apply(Object o) { return o.n(); } })); }
  void on() { two(new ArrayList<>() { int z = nope; }); }
  void oo() { ok(li(p -> { class L { int q = zz; } return ""; })); }
  void op() { ok(Map.of("a", li(p -> p.n())).get("a").get(zz)); }
  void oq(boolean b) { ok(b ? li(p -> p.n()) : "a"); }
  void or() { ok(li((String p) -> p.n())); }
  void os() { ok(li(String::nope)); }
  int ot() { return li(p -> p.n()); }
  void ou() { String s = li(p -> p.n()); }
  void ov() { Object o = nope.x(li(p -> p.n())).y(li(p -> zz)); }
  static <T extends Number> T num(T t) { return t; }
  interface I { void m(); } static abstract class J { }
 void ia() { new I(li(li(p -> p.n()))) { public void m() {} }; }
 void ib() { new I(li(p -> p.n())) { public void m() {} }; }
 void ic() { new J(li(li(p -> p.n()))) { }; }
 void id() { new I(li(li(p -> p.n()))); }
 void ie() { new I(li(nope)) { public void m() {} }; }
 void iz() { new I(p -> p.n()) { public void m() {} }; }
}
