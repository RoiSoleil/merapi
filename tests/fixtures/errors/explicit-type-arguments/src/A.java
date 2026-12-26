import java.util.*;
class A<T> {
  <U> A(U u) { }
  static <V> void f(V v) { }
  Object a = Arrays.<List>asList(null, null);
  Object b = Arrays.<List<Map>>asList(null, null);
  Object c = new <List>A<String>(null);
  Object d = new <List>A<List>(null) { };
  java.util.function.Consumer<List<String>> e = A::<List>f;
  void g() { A.<Map>f(null); this.<Map.Entry>h(null); }
  <W> A<W> h(W w) { return null; }
  Object i = Arrays.<Class>asList(Arrays.<Map[]>asList(null, null).get(0).getClass());
  A(int x, long y, long z) { <Map>this(null); }
  A(int x) { this(Arrays.<List>asList(null, null), 1); }
  A(List x, int y) { }
  Runnable r = () -> { A.<Map>f(null); };
  @SuppressWarnings("rawtypes") Object z = Arrays.<List>asList(null, null);
}
class B<X extends Number> { <Y extends List<String>> void q(Y y) { this.<ArrayList<String>>q(null); Object o = Arrays.<B<String>>asList(null, null); } }
