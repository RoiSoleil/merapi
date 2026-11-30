import java.util.List;
import java.util.function.Function;

class T {
  static class Base {}

  static List<String> names(Class<Base> c) {
    return null;
  }

  static void takesIntFn(Function<Class, Integer> f) {}

  static void w(String s, Function<Class, Integer>... fs) {}

  static <X extends Class> void g2(Function<X, Integer> f, int i) {}

  void arity() {
    takesIntFn(T::names, 1);
  }

  void varargs() {
    w("bad", T::names, T::names);
  }

  void generic() {
    g2(T::names, "x");
  }
}
