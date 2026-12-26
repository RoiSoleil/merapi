import java.util.*;
class A<P> {
  static Object f(Class<? extends Enum> c, String s) { return Enum.valueOf(c, s); }
  <S extends Set<P>> A(Class<S> c) { }
  A() { this(HashSet.class); }
  static Object n() { return new A<String>(HashSet.class); }
  <S extends Set<P>> void q(Class<S> c) { q(HashSet.class); this.q(TreeSet.class); }
  static class C1 implements Comparable { public int compareTo(Object o) { return 0; } }
  static class C2 implements Comparable<C2> { public int compareTo(C2 o) { return 0; } }
  static class C3 extends C2 { }
  void r(List<C1> a, List<C2> b, List<C3> c, List<String> d) {
    Collections.sort(a); Collections.sort(b); Collections.sort(c); Collections.sort(d);
    C1 m = Collections.max(a); C3 n = Collections.max(c); Arrays.asList(HashSet.class, TreeSet.class);
    a.stream().sorted().toList();
  }
  static class B<T> extends A<T> {
    B() { super(HashSet.class); }
    <U extends Comparable<U>> U o(U u) { return u; }
    void p(C1 x, C2 y, C3 z) { o(x); o(y); o(z); o("a"); o(1); C1 v = o(x); }
  }
  static <E extends Enum<E>> E i(Class<E> c, String s) { return Enum.valueOf(c, s); }
}
