import java.util.Arrays;
import java.util.List;
import java.util.function.IntFunction;
import java.util.stream.Stream;

public class Main {
  interface Path<T, P> {
    String dotPath();
  }

  interface Key<T> {
    static <T> Key<T> of(Class<T> type) {
      return () -> type.getSimpleName();
    }

    String name();
  }

  static <T> String paths(Path<T, ?>... paths) {
    return "paths " + paths.length;
  }

  static String paths(String... paths) {
    return "strings " + String.join(",", paths);
  }

  static String values(String... values) {
    return "strings";
  }

  static String values(Key<?>... values) {
    return "keys " + values.length;
  }

  static <A> A[] arr(IntFunction<A[]> g) {
    return g.apply(1);
  }

  public static void main(String[] args) {
    List<String> names = List.of("a", "b");
    System.out.println(paths(names.stream().toArray(String[]::new)));
    System.out.println(paths(names.stream().map(String::toUpperCase).toArray(String[]::new)));
    System.out.println(paths(arr(String[]::new)).startsWith("strings"));
    System.out.println(values(Stream.of(String.class, Integer.class).map(Key::of).toArray(Key<?>[]::new)));
    System.out.println(Arrays.toString(arr(Integer[]::new)));
  }
}
