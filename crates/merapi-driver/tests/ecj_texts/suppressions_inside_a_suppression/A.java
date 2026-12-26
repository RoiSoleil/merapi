@SuppressWarnings("unchecked")
class A {
  interface I<T> {
    @SuppressWarnings({ "unchecked", "varargs" })
    I<T> x(T t, T... ts);
  }
  @SuppressWarnings("rawtypes")
  static class D<T> {
    @SuppressWarnings("unchecked")
    void y(java.util.List l) {
      @SuppressWarnings("unchecked")
      java.util.List<String> z = l;
      z.get(0);
    }
    @SuppressWarnings("rawtypes")
    java.util.List w;
  }
  @SuppressWarnings({ "unchecked", "unused" })
  static <T> void z(T... ts) {
    @SuppressWarnings("unused")
    int i;
  }
}
