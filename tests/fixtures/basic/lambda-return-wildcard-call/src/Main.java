import java.util.Collection;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;
import java.util.function.BiFunction;
import java.util.stream.Collectors;

public class Main {
  interface Message<T> {
    T payload();
  }

  interface Query<T> {
    String name();
  }

  interface Fn<T> {}

  record Named<T>(String name) implements Query<T> {}

  static String idOf(Message<?> m) {
    return String.valueOf(m.payload());
  }

  static List<Message<?>> correlate(List<String> failed, Collection<Message<?>> messages) {
    return failed.stream()
        .map(id -> messages.stream()
            .filter(msg -> idOf(msg).equals(id))
            .findFirst()
            .orElseThrow(() -> new IllegalStateException(id)))
        .collect(Collectors.toList());
  }

  static <T> Query<?> clear(Query<T> q, String suffix) {
    return new Named<T>(q.name() + suffix);
  }

  static List<Query<?>> cleared(List<Query<?>> queries) {
    return queries.stream().map(q -> clear(q, "!")).collect(Collectors.toList());
  }

  static <T, R> Fn<?> wrap(Class<?> type, List<String> names) {
    return new Fn<Object>() {
      public String toString() {
        return type.getSimpleName() + names;
      }
    };
  }

  static <K, V, R> List<R> mapEntries(Map<K, V> map, BiFunction<? super K, ? super V, ? extends R> f) {
    return map.entrySet().stream().map(e -> f.apply(e.getKey(), e.getValue())).collect(Collectors.toList());
  }

  static List<Fn<?>> wrapped(Map<Class<?>, List<String>> byType) {
    return mapEntries(byType, (type, names) -> wrap(type, names));
  }

  public static void main(String[] args) {
    Message<String> m = () -> "a";
    System.out.println(correlate(List.of("a"), List.of(m)).size());
    List<Query<?>> qs = List.of(new Named<String>("x"), new Named<Integer>("y"));
    System.out.println(cleared(qs).stream().map(Query::name).collect(Collectors.joining(",")));
    Map<Class<?>, List<String>> byType = new TreeMap<>((a, b) -> a.getName().compareTo(b.getName()));
    byType.put(String.class, List.of("s"));
    byType.put(Integer.class, List.of("i", "j"));
    System.out.println(wrapped(byType));
  }
}
