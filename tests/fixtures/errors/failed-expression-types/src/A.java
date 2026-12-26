import java.util.*;
import java.util.stream.*;
class A {
  boolean a(Object o) { return o *= this || true; } int b(boolean f) { return f += 1; } String c(int i) { return i -= "a"; } boolean d(String s) { return s -= nope; } int e(int i) { return i += nope; } String f(int i) { return i += nope; } void g(int i) { String s = i += i || 1; (i += nope).foo(); }
  Object h(List<String> l) { return l.stream().map((Object) x -> x).toList(); } boolean i(List<String> l) { return l.stream().anyMatch((Object) e -> e.equals("q")); }
  void j() { String s = (Runnable) x -> 1; Runnable r = (Runnable) () -> { return 1; }; ((Runnable) x -> { }).run(1); ((Comparable<String>) x -> "a").foo(); Object o = (String) A::new; int k = (Object) () -> { }; }
}
interface I { final boolean equals(I o); private final void p() { } static final void s() { } }
record R(int x) implements I { public boolean equals(I o) { return true; } }
class T { boolean t(int a, int b) { if ((a & b) += 0) { } final int c = 1; if (c += 1) { } return (a + b) += 1; } }
class S implements java.io.Serializable { static final long serialVersionUID = 1; private final Nope[] v = null; Nope w; Nope[][] x; Object y; Object[] z; }
