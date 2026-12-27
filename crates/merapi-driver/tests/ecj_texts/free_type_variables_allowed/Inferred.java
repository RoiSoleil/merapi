import org.eclipse.jdt.annotation.*; import java.util.*;
class Inferred {
 <T> List<T> k(List<T> a, List<T> b) { return a; }
 <T> T pick(Collection<? extends T> c) { return c.iterator().next(); }
 @NonNull String q(@Nullable String z) {
  String w = z;
  @NonNull String v = w;
  return z == null ? w : z;
 }
 @NonNull String r(boolean b) {
  String w = "";
  if (b) w = null;
  take(w);
  return w;
 }
 void take(@NonNull String s) { }
 void lo(boolean b) { String w = ""; while (b) { take(w); if (b) w = null; } @NonNull String u; u = w; }
 @NonNull String f = b() ? "" : null; boolean b() { return true; }
 @NonNull Object g(boolean b) { Object o = b ? null : "x"; return o; }
}
class Free<T> { T f; T g; T m() { return null; } void n(T t) { t.hashCode(); m().hashCode(); f.hashCode(); this.f.hashCode(); @NonNull Object o = t; @NonNull T u = t; take(t); take(m()); take(f); T z = null; z = t; T w = t; w.toString(); f = null; n(null); g = b() ? t : null; T a = m(); a.hashCode(); Free<T> c = this; c.f.hashCode(); c.m().hashCode(); }
 Free() { f = null; } Free(int x) { } boolean b() { return true; } void take(@NonNull Object o) { } <U> U gen(U u) { u.hashCode(); if (b()) return null; return u; } <U extends Number> void bnd(U u) { u.intValue(); } T arr(T[] ts, List<T> l) { ts[0].hashCode(); l.get(0).hashCode(); for (T t : l) t.hashCode(); T q; if (b()) q = null; else q = ts[0]; q.hashCode(); return q; } void sync(T t) { synchronized (t) { } } String s(T t) { return "" + t; } Runnable lam(T t) { return () -> t.hashCode(); } Runnable ref(T t) { return t::hashCode; } @Nullable T nt() { return null; } @NonNull T nn(T t) { return t; } @NonNull T cond(T t) { return b() ? t : m(); } static <V> V st(List<V> v) { return v.get(0); } void call(List<T> v) { st(v).hashCode(); @NonNull Object x = st(v); } }
class Bound extends Free<String> { void d() { m().hashCode(); f.hashCode(); @NonNull String s = m(); } }
