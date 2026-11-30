import java.util.List;
import java.util.function.Function;
import java.util.function.Supplier;

class T {
  static <V> List<V> f(Supplier<List<V>> s) {
    return null;
  }

  static <V> V failing(Function<String, Integer> f, V v) {
    return v;
  }

  void supplier() {
    String r = f(() -> "x");
  }

  void plainFormal() {
    Integer i = failing(s -> "x", 1);
  }
}
