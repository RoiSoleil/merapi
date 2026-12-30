import java.util.*;
import java.util.concurrent.atomic.*;
import java.util.function.*;
class A {
  interface I<T> {}
  static class B<T> {}
  static <T extends I<? super String>> void foo(B<? super T> b) {}
  static <T> void raw(T c, Class<? extends T> e, T last) {}
  static <T> T choose(T a, T b) { return a; }
  static <B, S extends B> S read(AtomicReference<B> r) { return null; }
  void m(B<I<? super Integer>> b, Set<String> s, Integer[] i, Float[] f) {
    foo(b);
    raw(s, HashSet.class, s);
    String x = choose(1, 2.0);
    String y = choose("", 1);
    String z = choose(i, f);
    String t = Arrays.asList(3, 3.1);
  }
  UnaryOperator<String> a(AtomicReference<Function<?, ?>[]> r) { return read(r); }
}
