package merged_switches;

import java.util.function.Function;
import java.util.function.Supplier;

public class Main {
  enum E {
    A,
    B
  }

  static <T> Supplier<T> id(Supplier<T> s) {
    return s;
  }

  static void p(Object... all) {
    for (Object o : all) {
      System.out.println(o instanceof Supplier<?> s ? s.get() : o);
    }
  }

  static void patterns(Object o) {
    Function<Object, Object> a = q -> switch (q) { case String s -> s; default -> 1; };
    Function<Object, Object> b = q -> switch (q) { case String s -> s; default -> 1; };
    Function<Object, Object> c = q -> switch ((q)) { case String s when s.isEmpty() -> 2; default -> 1; };
    Function<Object, Object> d = q -> switch ((q)) { case String s when s.isEmpty() -> 2; default -> 1; };
    p(a.apply(o), b.apply(o), c.apply(o), d.apply(o));
  }

  static void plain(int x, String s, E e) {
    p(id(() -> switch (s) { case "a" -> 1; default -> 2; }), id(() -> switch ((s)) { case "a" -> 1; default -> 2; }));
    p(id(() -> switch (e) { case A -> 1; case B -> 2; }), id(() -> switch ((e)) { case A -> 1; case B -> 2; }));
    p(id(() -> (x > 1) ? (s) : ("b")), id(() -> x > 1 ? s : "b"));
    Supplier<Object> c = x > 1 ? () -> (x > 2 ? (x) : 1) : (() -> ((x > 2) ? x : (1)));
    Object o = new Object() {
      final Supplier<Object> f = () -> (x > 2 ? (x) : 1);
      final Supplier<Object> g = () -> x > 2 ? x : 1;

      public String toString() {
        return f.get() + "," + g.get();
      }
    };
    p(c, o);
  }

  public static void main(String[] args) {
    patterns("q");
    plain(3, "a", E.B);
  }
}
