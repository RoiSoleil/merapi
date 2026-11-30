import java.util.List;
import java.util.function.Function;
import java.util.function.Supplier;

class T {
  static class Base {}

  static List<String> names(Class<Base> c) {
    return null;
  }

  static void m(Function<Class, Integer> f) {}

  static void m(Supplier<String> s) {}

  static void v(Function<Class, Integer> f, int... xs) {}

  static <X> void g(Function<X, Integer> f, X x) {}

  static void takesIntFn(Function<Class, Integer> f) {}

  static void takesTwo(Function<Class, Integer> f, Function<Class, List> g) {}

  void overloads() {
    m(T::names);
  }

  void varargs() {
    v(T::names, 1, 2);
  }

  void rigid() {
    g(T::names, "x");
  }

  void conditional(boolean b) {
    takesIntFn(b ? T::names : T::names);
  }

  void otherArgument() {
    takesTwo(T::names, T::names);
  }
}
