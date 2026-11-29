import java.util.Map;

class T {
  static class Type<V> {
    static <V> Type<V> type(Class<V> c) {
      return null;
    }
  }

  void wrong(Map.Entry<String, ?> o, boolean flag) {
    Type<String> a = Type.type(o.getValue() != null ? o.getValue().getClass() : null);
    Type<?> b = Type.type(flag ? o.getValue().getClass() : "text");
  }
}
