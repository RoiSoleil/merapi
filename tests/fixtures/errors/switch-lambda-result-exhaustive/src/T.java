import java.util.function.Function;

class T {
  sealed interface Shape permits Circle, Square {}

  record Circle(int r) implements Shape {}

  record Square(int s) implements Shape {}

  static <A, R> R apply(A a, Function<A, R> f) {
    return f.apply(a);
  }

  void errors(Shape shape) {
    String b = apply(shape, s -> switch (s) {
      case Circle c -> "circle";
    });
  }
}
