import java.util.*;
import java.util.function.*;
class Late0 {
  static <X, A, B extends A> B f(X x, A a, Consumer<? super B> c) { return null; }
  static <X, A, B extends A> List<B> g(X x, A a, Consumer<? super B> c) { return null; }
  static <T> T id(T t) { return t; }
  static void m(Consumer<Integer> ci, Consumer<Thread> ct, Consumer<Object> co, Consumer<Runnable> cr) {
    f(1, "s", ci); f(1, "s", ct); f(1, 2, ci); f(1, "s", co); f(1, "s", cr); f(1, 1L, cr);
    id(f(id(1), id("s"), ci)); id(g(1, "s", ci)); String s = f(1, "s", ci); List<? extends Runnable> l = g(1, "s", co); f(() -> 1, "s", ci);
  }
}
