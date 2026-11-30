import java.util.List;
import java.util.Optional;
import java.util.function.Function;

class T {
  static <R> R pick(Function<Class, ? extends R> f) {
    return null;
  }

  static List raw(Class c) {
    return null;
  }

  void inner() {
    List<String> r = pick(c -> {
      Optional.of("a").map(s -> Optional.of(s).map(t -> t.length()));
      return raw(c);
    });
  }

  static <V> V failing(Function<String, Integer> f, V v) {
    return v;
  }

  void eagerFailure() {
    Integer i = failing(s -> "x", 1);
  }
}
