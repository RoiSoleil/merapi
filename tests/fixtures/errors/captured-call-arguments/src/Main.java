import java.util.*; import java.util.function.*;
abstract class Main<T, F> { abstract int cmp(T a, T b); Function<F, ? super T> f; Function<F, ? extends Number> g; List<? super Integer> s; List<?> q; abstract void cl(Class<Object> c); abstract Object o();
  void a(F x) { cmp(f.apply(x), null); T t = f.apply(x); String u = f.apply(x); String v = g.apply(x); String w = s.get(0); String y = q.get(0); T z = s.get(0); cl(o().getClass()); Class<Object> c = o().getClass(); cl("".getClass()); int i = s.get(0); int j = f.apply(x); st(q.get(0)); st(g.apply(x)); st(s.get(0)); st(q); st(lq()); st(gq(1)); st(id(q)); } List<?> lq() { return q; } <Z> List<? extends Z> gq(Z z) { return null; } <Z> Z id(Z z) { return z; }
  abstract void st(String s);
  <U extends List<?>> void b(U u, U[] us, List<? extends U> l) { String a = u; a = us; a = l.get(0); st(u); st(l.get(0)); a = l; }
}
