class Outer<T> { class Maybe<U> { } class Sub<V> extends Maybe<V> { } static class S<W> { } }
class A<Z> {
  void a(Outer<? extends Number>.Maybe<Long> m) { Object x = (Outer<?>.Maybe<Long>) m; }
  void b(Outer<?>.Maybe<Long> m) { Object x = (Outer<? extends Number>.Maybe<Long>) m; }
  void c(Outer<? extends Number>.Maybe<Long> m) { Object x = (Outer<? super Integer>.Sub<Long>) m; }
  void d(Outer<Z>.Sub<Long> m) { Object x = (Outer<?>.Maybe<?>) m; }
  void e(Outer<? extends Number>.Maybe<Long> m) { Object x = (Outer<Z>.Maybe<?>) m; }
  void f(Outer.Maybe m) { Object x = (Outer<? extends Number>.Maybe<Long>) m; }
  boolean g(Outer<? extends Number>.Maybe<Long> m, Outer<? extends CharSequence>.Maybe<Long> n) { return m == n; }
  boolean h(Outer<? extends Number>.Maybe<Long> m, Outer<?>.Maybe<Long> n) { return m == n; }
  boolean i(Outer<String>.Sub<Long> m, Outer<?>.Maybe<Long> n) { return m != n; }
}
