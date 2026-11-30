import java.util.Arrays;
import java.util.List;
import java.util.function.Function;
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

  interface Objects {
    Object[] make(int n);
  }

  interface Strings {
    String[] make(int n);
  }

  static String maker(Objects o) {
    return "objects " + o.make(1).length;
  }

  static String maker(Strings s) {
    return "strings " + s.make(2).length;
  }

  static String sized(IntFunction<Object[]> f) {
    return "objects";
  }

  static String sized(Strings s) {
    return "strings";
  }

  static <A> A[] arr(IntFunction<A[]> g) {
    return g.apply(1);
  }

  static <T> String[] make(T x, Function<T, String[]> f) {
    return f.apply(x);
  }

  static <T> String[] grow(Function<T, String[]> f, T x) {
    return f.apply(x);
  }

  public static void main(String[] args) {
    List<String> names = List.of("a", "b");
    System.out.println(paths(names.stream().toArray(String[]::new)));
    System.out.println(paths(names.stream().map(String::toUpperCase).toArray(String[]::new)));
    System.out.println(paths(arr(String[]::new)).startsWith("strings"));
    System.out.println(values(Stream.of(String.class, Integer.class).map(Key::of).toArray(Key<?>[]::new)));
    System.out.println(Arrays.toString(arr(Integer[]::new)));
    System.out.println(make(2, String[]::new).length);
    System.out.println(grow(String[]::new, 3).length);
    System.out.println(maker(String[]::new));
    System.out.println(sized(String[]::new));
  }
}
