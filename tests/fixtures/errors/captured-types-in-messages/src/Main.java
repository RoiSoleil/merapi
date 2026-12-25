import java.util.*;
abstract class Main<K, V> {
  abstract void put(K k, Iterable<? extends V> v); abstract Comparator<? super K> cmp(); Comparator<? super K> fl;
  void a(Iterable<? super V> p, K k, Main<?, ?> f, Map<?, ? extends V> m) {
    put(k, p);
    Comparator<? extends K> c1 = cmp();
    Comparator<? extends K> c2 = fl;
    Comparator<? extends K> c3 = this.fl;
    Comparator<? extends K> c4 = (cmp());
    Iterable<? extends V> i = p;
    String s = p; s = p; String t = f.fl; String u = m.entrySet(); String v = m;
    put(k, k == null ? p : p); nope(p, m); p.nope(); new Main<K, V>(p) { }; new ArrayList<K>(1, p); this.foo(p); f.foo(m);
    Object o = p + 1; o = -p; if (p) { } int z = p; for (String q : p) { } for (String q : m) { } switch (p) { } synchronized (1) { } throw p; }
  Iterable<? extends V> r(Iterable<? super V> p) { return p; }
  Main<Object, ?> q(Main<?, ?> p) { return p; }
  boolean w(Iterable<? super V>[] p) { String s = p[0]; String t = p; p[0] = 1; p = p[0]; return p[0]; }
}
