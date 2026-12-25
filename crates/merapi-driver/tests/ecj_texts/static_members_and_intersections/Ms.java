import java.util.*;
class Ms<T> { static class In<U> { static class K { } } static class Pl { } interface N<Q extends Number> { } interface M { }
  Map<String, String>.Entry<String, String> a; Ms<String>.In<Integer> b; Ms<String>.Pl c; Ms<String>.In.K d; Map<String, String>.Entry[] e;
  void m(Object o) { Object x = (N<Integer> & M) o; x = (M & N<Integer>) o; x = (Ms<String> & M) o; x = (List<String> & Comparable<String> & M) o; }
  static <E> E[] v(E... es) { Object[] q = es; w(es); return es; } @SafeVarargs static <E> void w(E... es) { v(es); Object o = (Object) es; } }
