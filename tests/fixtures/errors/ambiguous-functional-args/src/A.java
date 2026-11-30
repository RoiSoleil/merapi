import java.util.function.Function;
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
  }
}
