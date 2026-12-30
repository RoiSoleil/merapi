import java.util.*;
class A {
  static <T> Iterable<T> concat(Iterable<? extends Iterable<? extends T>> e) { return null; }
  interface OO<T, E> {}
  interface TO<T> extends OO<String, T> {}
  interface TT extends TO<String> {}
  static <E> TO<E> combine(TT x, TO<? super E> y) { return null; }
  static <E, T> TO<T> combine(TO<? super E> x, OO<E, T> y) { return null; }
  interface M<T> {}
  static <E> M<Iterable<? extends E>> contains(M<? super E> m) { return null; }
  static void all(M<? super Collection<? extends Number>> m) {}
  void m(Collection<Collection<? extends Runnable>> q, TT a, TO<Object> b, M<Number> n) {
    Iterable<Runnable> c = concat(q);
    combine(a, b);
    all(contains(n));
  }
}
