import java.util.ArrayList;
import java.util.Collection;
import java.util.Collections;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.Objects;
import java.util.Optional;
import java.util.stream.Collectors;

public class Main {
  static class Config<T> {
    Class<? super T> superClass;

    Config<T> setSuperClass(Class<? super T> c) {
      superClass = c;
      return this;
    }
  }

  static <V> V fail(String message) {
    throw new IllegalStateException(message);
  }

  static <T> List<T> wrap(T t) {
    List<T> out = new ArrayList<>();
    out.add(t);
    return out;
  }

  static <T> String of(Class<T> c) {
    return "class " + c.getSimpleName();
  }

  static String of(Object o) {
    return "object";
  }

  static String of(java.lang.reflect.Type t) {
    return "type " + t.getTypeName();
  }

  static Long count(List<String> services) {
    return services == null ? 0L : services.size();
  }

  static long total(List<String> services) {
    Long ret;
    ret = services == null ? 0L : services.size();
    return ret;
  }

  static Long sized(List<String> l) {
    return !l.isEmpty() ? l.size() : 0L;
  }

  static int index(int found) {
    return found >= 0 ? found : fail("none");
  }

  static <T> String proxy(Class<T> type) {
    Config<T> c = new Config<T>().setSuperClass(type.isInterface() ? Object.class : type);
    return c.superClass.getSimpleName();
  }

  static Object payload(boolean extract, Object message, byte[] payload) {
    List<?> l = wrap(extract && message instanceof Map m && m.containsKey("payload") ? m.get("payload") : payload);
    return l.get(0);
  }

  static List<Object> texts(List<?> items) {
    return items.stream()
        .map(item -> item instanceof Map<?, ?> map ? map.get("text") : item)
        .filter(Objects::nonNull)
        .collect(Collectors.toList());
  }

  static List<?> lower(List<?> names) {
    return names.stream().map(name -> name instanceof String text ? text.toLowerCase() : name).toList();
  }

  static Collection<?> unified(Object value) {
    return Optional.ofNullable(value)
        .map(v -> (v instanceof Collection<?> col) ? col : Collections.singletonList(v))
        .orElseGet(Collections::emptyList);
  }

  static String info(Object object) {
    return of(object instanceof Class object2 ? (Class<?>) object2 : object.getClass());
  }

  static long switched(boolean c, int n) {
    Long v = c ? switch (n) {
      case 0 -> 1;
      default -> 2;
    } : 3L;
    return v;
  }

  static Object s = "field";

  static <T> T id(T t) {
    return t;
  }

  static int takes(List<String> l) {
    return l.size();
  }

  static int shadowed(Object o) {
    return takes(o instanceof String s ? List.of(id(s)) : List.of());
  }

  static int deep(boolean c, List<String> l) {
    return takes((c ? id((c ? id((c ? id((c ? id((c ? id((c ? id((c ? id((c ? id((c ? id((c ? id((c ? id((c ? id(l) : List.of())) : List.of())) : List.of())) : List.of())) : List.of())) : List.of())) : List.of())) : List.of())) : List.of())) : List.of())) : List.of())) : List.of()));
  }

  static Number narrow(String source) {
    return Optional.ofNullable(source)
        .map(text -> (Number) Long.parseLong(text, 16))
        .map(value -> value.longValue() == (int) value.longValue() ? value.intValue() : value)
        .orElse(null);
  }

  public static void main(String[] args) {
    System.out.println(count(null) + " " + count(List.of("a", "b")) + " " + total(List.of("c")));
    System.out.println(sized(List.of("x")) + " " + index(3));
    System.out.println(proxy(Runnable.class) + " " + proxy(String.class));
    Map<String, Object> m = new HashMap<>();
    m.put("payload", "p");
    System.out.println(payload(true, m, new byte[0]) + " " + (payload(false, m, new byte[2]) instanceof byte[]));
    System.out.println(texts(List.of(Map.of("text", "t"), "plain")));
    System.out.println(lower(List.of("ABC", 1)));
    System.out.println(unified(List.of(1, 2)) + " " + unified("x") + " " + unified(null));
    System.out.println(info(String.class) + " " + info(3));
    System.out.println(switched(true, 0) + " " + switched(true, 5) + " " + switched(false, 0));
    System.out.println(shadowed("x") + " " + shadowed(1) + " " + deep(true, List.of("a", "b")));
    System.out.println(narrow("ff") + " " + narrow("ffffffffff") + " " + narrow(null));
  }
}
