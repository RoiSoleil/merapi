import java.util.*;
class A {
  static void v(Object... o) { }
  static <T> void g(T... t) { }
  static void p(int... o) { }
  static void q(Object[]... o) { }
  static void r(String s, Number... n) { }
  A(Object... o) { }
  void b(String[] s, char[] c, int[] i, Object o, Object[][] oo, Integer[] n, List<String>[] l) {
    v(s); v(null); v((Object[]) s); v(c); v(i); v(o); v(oo); v(n); v(l); g(s); g(null); g(c); p(null); p(i); q(null); q(oo);
    r("", n); r("", null); r(null); new A(s); new A(null); new A(n) { }; Arrays.asList(null); String.format("", s); String.format("", null); String.format("", n);
    this.<Object>g(s); Objects.hash(null); Objects.hash(s);
  }
  class C extends A { C() { super(null); } C(String[] s) { super(s); } C(int[] i) { this(new String[0]); } }
  enum E { P(null); E(String... s) { } }
}
