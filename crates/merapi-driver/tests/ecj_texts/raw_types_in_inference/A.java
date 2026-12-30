import java.util.*;
import java.util.stream.*;
class A {
  static class Foo<T> {}
  static class Bar<T> {}
  static <T> Bar<T> bar(T t) { return null; }
  static <Q> Foo<Q> method(Bar<? extends Foo<Q>> f) { return null; }
  static <K, V, M extends Map<K, V>> M map(M m) { return m; }
  static <T extends Comparable<T>> void sort(List<T> l) {}
  static <T> void same(T[] a, List<? super T> b) {}
  interface J<T> {}
  void m(Foo raw, Map rawMap, List<Comparable> l, J[] a, List<J<?>> b) {
    method(bar(raw));
    int c = Stream.of(rawMap).map(A::map).findFirst().get().size();
    sort(l);
    same(a, b);
  }
}
