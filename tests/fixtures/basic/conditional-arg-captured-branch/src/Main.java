import java.util.LinkedHashMap;
import java.util.Map;

public class Main {
  static class Type<T> {
    final Class<T> c;

    Type(Class<T> c) {
      this.c = c;
    }

    static <T> Type<T> type(Class<T> c) {
      return new Type<>(c);
    }

    public String toString() {
      return c == null ? "none" : c.getSimpleName();
    }
  }

  static Map<String, Type<?>> typeMap(Map<String, ?> vars) {
    Map<String, Type<?>> types = new LinkedHashMap<>();
    for (Map.Entry<String, ?> o : vars.entrySet()) {
      types.put(o.getKey(), Type.type(o.getValue() != null ? o.getValue().getClass() : null));
    }
    return types;
  }

  public static void main(String[] args) {
    Map<String, Object> vars = new LinkedHashMap<>();
    vars.put("a", "text");
    vars.put("b", 3);
    vars.put("c", null);
    System.out.println(typeMap(vars));
  }
}
