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

  static class Box<V> {
    Box(Class<Base> c) {}
  }

  static void takesIntFn(Function<Class, Integer> f) {}

  static void takeBox(Function<Class, Box<Integer>> f) {}

  void assigned() {
    Function<Class, Integer> g = this::names;
  }

  void explicitConstructor() {
    Function<Class, Box<Integer>> g = Box<String>::new;
    takeBox(Box<String>::new);
  }

  void argument() {
    takesIntFn(this::names);
    takesIntFn(this::rawNames);
  }
}
