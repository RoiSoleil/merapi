import java.io.Serializable;
import java.util.List;
import java.util.Optional;
import java.util.function.Supplier;
class A {
  interface I { }
  static class C { }
  static void f(Object a) { }
  static <X extends Number> void f(X a) { }
  static void h(long a) { }
  static <X> void h(X a) { }
  void intersections(Object o) {
    Runnable r = (Runnable & Serializable) o;
    boolean b = (Runnable & Serializable) o == null;
    assert (Runnable & Serializable) o != null;
    synchronized ((Runnable & Serializable) o) { r.run(); }
  }
  <X> Supplier<Object> x(List<String> l) { return () -> (X) l; }
  <X> Supplier<Object> y(C c) { return () -> (X) c; }
  <X, U extends X> Object z(List<String> l, int i) {
    Object v = (X) l;
    v = (U) l;
    return switch (i) { case 1 -> (X) l; default -> v; };
  }
  <Y extends Comparable<String>> Object bound(I i, String[] a) { Object v = (Y) i; return v; }
  <N extends Number> Object number(I i) { Object v = (N) i; return v; }
  void overloads(String s, int i) { f((Object) s); h((long) i); }
  void captures(List<? extends C> l, C c) {
    Optional.of((C) l.get(0));
    List.of((C) l.get(0), c);
  }
}
