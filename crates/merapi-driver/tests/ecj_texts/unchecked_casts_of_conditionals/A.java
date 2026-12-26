import java.util.*;
class A {
  interface M<T> { }
  static <T> M<T> nul() { return null; }
  static <E> void g(M<? super E> i, boolean b, List<? super E> l) {
    Object o = (M<? super E>) (b ? nul() : i);
    o = (List<? super E>) (b ? l : null);
    o = (M<? super E>) (b ? null : i);
    o.hashCode();
  }
  static void h(M<? super String> i, M<? extends Number> j, M<?> k, boolean b, M<String> s) {
    Object o = (M<? extends Number>) (b ? j : j);
    o = (M<?>) (b ? k : k);
    o = (M<String>) (b ? s : s);
    o.hashCode();
  }
  @SuppressWarnings("unchecked")
  static <E> void n(List<M<? super E>> l, M<? super E> i) {
    l.add((M<? super E>) (i == null ? nul() : i));
  }
}
