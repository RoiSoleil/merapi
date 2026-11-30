import java.util.List;
import java.util.Map;
import java.util.Objects;
import java.util.Set;
import java.util.function.Supplier;
import java.util.stream.Collectors;
import java.util.stream.Stream;

public class Main {
  interface Sort<T> {
    String name();
  }

  record Asc<T>(String name) implements Sort<T> {}

  static Sort<?> invert(Sort<?> sort) {
    return new Asc<Object>("-" + sort.name());
  }

  static List<Sort<?>> invert(List<Sort<?>> sorts) {
    return sorts.stream().map(Main::invert).toList();
  }

  static Class<?> load(String name) {
    try {
      return Class.forName(name);
    } catch (ClassNotFoundException e) {
      throw new IllegalStateException(e);
    }
  }

  static List<Class<?>> loadAll(List<String> names) {
    return names.stream().map(Main::load).toList();
  }

  static Stream<Sort<?>> lookup(Map<String, Sort<?>> snapshots, Set<String> ids) {
    return ids.stream().map(snapshots::get).filter(Objects::nonNull);
  }

  interface Pub<T> {
    T first();
  }

  static <T> Pub<T> defer(Supplier<? extends Pub<? extends T>> supplier) {
    Pub<? extends T> p = supplier.get();
    return p::first;
  }

  static Pub<?> finish() {
    return () -> "finished";
  }

  static Pub<?> run() {
    return defer(Main::finish);
  }

  static String names(List<Class<? extends Object>> classes) {
    return classes.stream().map(Class::getSimpleName).collect(Collectors.joining(","));
  }

  public static void main(String[] args) {
    System.out.println(invert(List.of(new Asc<String>("a"), new Asc<Integer>("b"))).stream().map(Sort::name).toList());
    System.out.println(loadAll(List.of("java.lang.String", "java.util.List")));
    System.out.println(lookup(Map.of("k", new Asc<Long>("v")), Set.of("k", "z")).map(Sort::name).toList());
    System.out.println(run().first());
    List<Object> instances = List.of("s", 1);
    System.out.println(names(instances.stream().map(Object::getClass).toList()));
  }
}
