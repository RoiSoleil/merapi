import java.util.List;
import java.util.function.Function;

class T {
  static class Base {}

  List<String> names(Class<Base> c) {
    return null;
  }

  List rawNames(Class c) {
    return null;
  }

  static void takesIntFn(Function<Class, Integer> f) {}

  void assigned() {
    Function<Class, Integer> g = this::names;
  }

  void argument() {
    takesIntFn(this::names);
    takesIntFn(this::rawNames);
  }
}
