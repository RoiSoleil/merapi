import java.util.List;
import java.util.function.Consumer;
import java.util.function.Function;

class T {
  static class Base {}

  List<String> names(Class<Base> c) {
    return null;
  }

  void consume(Class<Base> c) {}

  static void takesIntFn(Function<Class, Integer> f) {}

  static void takesConsumerAnd(Consumer<Class> c, Function<Class, Integer> f) {}

  static <X> X ident(X x) {
    return x;
  }

  static <R> R pickInt(Function<Class, R> f, Integer i) {
    return null;
  }

  void parenthesized() {
    takesIntFn((this::names));
  }

  void insideLambda() {
    takesIntFn(c -> ident(this::names).hashCode());
  }

  void voidTarget() {
    takesConsumerAnd(this::consume, c -> "text");
  }

  void returnMismatch() {
    String s = pickInt(this::names, 1);
  }

  enum Kind {
    A(T::staticNames);

    Kind(Function<Class, Integer> f) {}
  }

  static List<String> staticNames(Class<Base> c) {
    return null;
  }

  void successfulVoidTarget() {
    Consumer<Class> c = this::consume;
  }
}
