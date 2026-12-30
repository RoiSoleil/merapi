class A { static class Adapter<T> { class Setter<V> {} public <V> Setter<V> makeSetter() { return null; } static class St<V> {} }
 static class X<T> extends Adapter<T> {
  public <V> X<T>.Setter<V> makeSetter() { return new X<T>().new Setter<V>() {}; }
  X<T>.Setter<T> f = new X<T>().new Setter<T>(); Adapter<T>.Setter<T> g = f; X<T>.Setter<T> h = g; X<String>.Setter<T> i = g;
  java.util.List<Adapter<T>.Setter<T>> l = new java.util.ArrayList<X<T>.Setter<T>>();  java.util.List<X<T>.Setter<T>> m = l;
  void q(X<T>.Setter<T> f) { q(g); Object o = (Adapter<T>.Setter<T>) f; }
 } }
