import java.util.function.*;
public class A { class V { V(int i) { } } static <T> V a(T t, Function<T, V> f) { return f.apply(t); }
  public static void main(String[] args) { a("", s -> new V(1)); a("", s -> null); int unused = 1; }
  static void two() { V v = new V(2); int unused = 1; a("", s -> null); }
  static void three() { a("", s -> null); a("", s -> new V(1)); int unused = 1; } }
