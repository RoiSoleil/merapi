import java.util.HashMap;
import java.util.Map;
import java.util.Optional;

public class Main {
  interface Value {
    String text();
  }

  interface Mirror {
    Map<? extends String, ? extends Value> values();
  }

  static Optional<? extends Value> get(Map<? extends String, ? extends Value> values, String n) {
    return Optional.ofNullable(values.get(n));
  }

  static Optional<? extends Mirror> find(boolean present) {
    Map<String, Value> m = new HashMap<>();
    m.put("value", () -> "v1");
    return present ? Optional.of(() -> m) : Optional.empty();
  }

  public static void main(String[] args) {
    var value = find(true).flatMap(m -> get(m.values(), "value"));
    System.out.println(value.map(Value::text).orElse("none"));
    Optional<? extends Value> other = find(false).flatMap(m -> {
      return get(m.values(), "value");
    });
    System.out.println(other.isPresent());
  }
}
