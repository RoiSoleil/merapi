import java.util.function.Function;
import java.util.function.IntSupplier;
import java.util.function.Supplier;
import java.util.function.ToIntFunction;

public class A {
  interface OnString {
    int f(String s);
  }

  interface OnObject {
    int f(Object o);
  }

  static void implicit(Function<String, Integer> f) {}

  static void implicit(ToIntFunction<String> f) {}

  static void params(OnString f) {}

  static void params(OnObject f) {}

  static void thrower(Integer i, IntSupplier s) {}

  static void thrower(Integer i, Supplier<Integer> s) {}

  static void three(Object a, String b) {}

  static void three(String a, Object b) {}

  static void three(CharSequence a, String b) {}

  static void tri(Object a, String b, Runnable r) {}

  static void tri(String a, Object b, Runnable r) {}

  static void tri(CharSequence a, String b, Runnable r) {}

  static void four(Object a, String b, Runnable r) {}

  static void four(String a, Object b, Runnable r) {}

  static void four(String a, String b, Object r) {}

  static void four(CharSequence a, String b, Runnable r) {}

  static int len(Object o) {
    return 0;
  }

  void m(boolean b) {
    implicit(s -> s.length());
    params(A::len);
    implicit((String s) -> {
      if (b) {
        return 1;
      }
      return Integer.valueOf(2);
    });
    thrower(1, () -> {
      throw new RuntimeException();
    });
    three("a", "b");
    tri("a", "b", () -> {});
    four("a", "b", () -> {});
  }

  <T> void sized(java.util.function.Function<T, String[]> f, T x) {}

  void arrays() {
    sized(String[]::new, (short) 3);
  }
}
