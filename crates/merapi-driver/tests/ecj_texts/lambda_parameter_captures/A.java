import java.util.*; import java.util.function.*; import java.util.concurrent.atomic.*;
class A {
  static class L<T> {}
  static <E> void put(List<E> l, E e) {}
  static <E> void each(List<E> l, BiConsumer<List<E>, E> c) {}
  static <E> void each1(List<E> l, Consumer<E> c) {}
  static <E> void one(E l) {}
  void t(List<? extends L<?>> l, List<? extends String> s, List<?> q) {
    each(l, (list, e) -> put(list, e));
    each(s, (list, e) -> put(list, e));
    each(q, (list, e) -> put(list, e));
    each(l, (list, e) -> list.add(e));
    each(l, (list, e) -> { put(list, e); });
  }
}
