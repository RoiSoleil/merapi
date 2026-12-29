import java.util.*;
import java.util.function.*;
interface G1<K, V> { List<V> get(Map<K, V> map); }
interface G2 { ArrayList get(Map map); }
interface G3 { Collection get(Map map); }
interface G4<K, V> { Collection<V> get(Map<K, V> map); }
interface GA<K, V> extends G1<K, V>, G2 { }
interface GB<K, V> extends G3, G1<K, V>, G2, G4<K, V> { }
interface GC<K, V> extends G4<K, V>, G2, G3, G1<K, V> { }
interface W1 { Object w(List<?> l); }
interface W2 { String w(List l); }
interface W12 extends W1, W2 { }
interface W21 extends W2, W1 { }
interface S1<T> { String s(Comparable<T> c, List<T> l); }
interface S2 { Object s(Comparable c, List l); }
interface S12<T> extends S1<T>, S2 { }
abstract class Abs<K, V> implements G1<K, V>, G2 { void t(Map<K, V> m) { V v = get(m).get(0); V u = this.get(m).get(0); } }
interface D1 { default Object d(List l) { return 1; } }
interface D2X extends D1 { String d(List l); }
class Main {
  static <T extends G1<String, String> & G2> void inter(T t, Map<String, String> m, Map<Integer, Integer> n) { String s = t.get(m).get(0); ArrayList l = t.get(n); }
  void a(GA<String, String> c, Map<String, String> m, Map<Integer, String> n, Map r) {
    String s = c.get(m).get(0); ArrayList x = c.get(n); Object o = c.get(r); String z = c.get(new HashMap<>()).get(0);
    Function<Map<String, String>, List<String>> f = c::get;
    Function<Map<Integer, String>, ArrayList> g = c::get;
    Function<Map<String, String>, Object> h = q -> c.get(q).get(0).length();
  }
  void b(GB<String, String> c, GC<String, String> d, Map<String, String> m, Map<Integer, String> n) {
    String s = c.get(m).get(0); s = d.get(m).get(0); ArrayList x = c.get(n); x = d.get(n);
  }
  void w(W12 w, W21 v, List<String> l, List r) { w.w(l); v.w(l); w.w(r); v.w(r); }
  void s(S12<String> x, List<String> l, List<Integer> m) { String s = x.s("a", l); Object o = x.s("a", m); }
  void e(GA<?, ? extends Number> c, Map<String, String> n) { ArrayList x = c.get(n); }
  void g(GA c, Map m) { ArrayList x = c.get(m); }
}
