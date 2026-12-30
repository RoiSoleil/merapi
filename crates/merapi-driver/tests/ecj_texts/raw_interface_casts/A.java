class A {
  interface Super<P> {}
  static class Y<C> implements Super<Integer> {}
  interface II extends Super<Double> {}
  static class S<X> extends Y<Byte> {}
  static final class F<X> extends Y<Byte> {}
  interface T<B> extends II {}
  Object m(S<Integer> s) { return (T) s; }
  Object n(F<Integer> f) { return (T) f; }
}
