import java.util.*;
class A {
  static class Foo<T> { T t; }
  static <T> List<T> wrap(Foo<? extends T> f) { return null; }
  void m(List<? extends Foo<? extends Number>> l, List<Integer> i) {
    wrap(l.get(0)).add(3.5);
    List<Number> n = wrap(l.get(0));
  }
}
