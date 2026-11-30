import java.util.List;
import java.util.function.Function;
import java.util.function.Supplier;

class T {
  sealed interface Shape permits Circle, Square {}

  record Circle(int r) implements Shape {}

  record Square(int s) implements Shape {}

  static <R> R get(Supplier<R> s) {
    return s.get();
  }

  static <A, R> R apply(A a, Function<A, R> f) {
    return f.apply(a);
  }

  void errors(int k, Shape shape, Object o) {
    List<String> a = get(() -> switch (k) {
      case 1 -> List.of("a");
      case "two" -> List.of("b");
      default -> List.of();
    });
    String b = apply(shape, s -> switch (s) {
      case Circle c -> "circle";
    });
    String c = get(() -> switch (o.hashCode() > 0) {
      case true -> "t";
      default -> "f";
    });
    String d = get(() -> switch (k) {
      case 1 -> {
        throw new IllegalStateException();
      }
      default -> {
        throw new IllegalArgumentException(undefined);
      }
    });
  }
}
