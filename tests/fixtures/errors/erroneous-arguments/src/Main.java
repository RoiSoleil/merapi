import java.util.*; import java.util.function.*;
class Main<K, V> {
  Main(Object o) { } Main() { } <T> void d2(int x) { int x = 1; } <T> Main(int y, Object z) { int y; }
  String a1(Map<?, ?> d) { return d.containsKey(nokey); }
  String a2() { return hashCode2(nokey); } boolean hashCode2(Object o) { return true; }
  String a3() { String s = hashCode2(nokey); s = hashCode2(nokey); return s; }
  String a4() { return this.hashCode2(nokey).foo(); }
  String a5() { return Objects.hash(nokey); }
  boolean a7(Object o) { if (hashCode3(nokey)) { } return !hashCode3(nokey); } Date hashCode3(Object o) { return null; }
  void a8() { hashCode2(hashCode3(nokey)); hashCode4(hashCode3(nokey)); int i = 1 + hashCode3(nokey); } void hashCode4(String s) { }
  String b1() { return ((List<?>) nokey).size(); }
  String b2() { return (Integer) nokey; }
  String b3() { return ((List<String>) nokey).foo(); }
  String c1() { return Arrays.asList(nokey); }
  String c3() { return id(nokey); } static <T> T id(T t) { return t; } static <T> List<T> li(T t) { return null; }
  String c4() { return li(nokey); }
  K<V> e1; K<V, V> e2; List<K<V>> e3; void e4(K<V> p) { K<V> l; } <T extends K<V>> void e5() { } class E6 extends K<V> { }
  Collection<V> f1() { return as().key(1); } SortedMap<K, Collection<V>> as() { return null; } Object f2() { return as().tailMap(null).key; } Object f3() { return as().tailMap(null).key(); }
  static class S { static @Override int s1(String s) { return 0; } }

  Object h1() { return Override.<K>nCopies(1, null); } Object h2() { return this.<K>nCopies(1); }
  int size; static void i1() { size.put(1, 2); size.f = 1; }
  String z1() { return nokey ? 1 : 2; } String z2() { return hashCode2(nokey) ? 1 : 2; }
}
