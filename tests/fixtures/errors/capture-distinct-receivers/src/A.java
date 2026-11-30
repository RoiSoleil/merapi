public class A {
  static class Box<T> {
    T id(T t) {
      return t;
    }

    void put(T t) {}

    T get() {
      return null;
    }
  }

  void m(Box<?> a, Box<?> b, Box<? extends Number> c) {
    a.id(b.id(null));
    a.id(a.id(null));
    a.put(b.get());
    c.put(c.get());
  }

  <T extends Box<?>> void n(T x, T y) {
    x.put(y.get());
    x.id(x.id(null));
  }
}
