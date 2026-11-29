import java.util.Arrays;
import java.util.Collections;
import java.util.List;
import java.util.function.Function;
import java.util.stream.Collectors;
import java.util.stream.Stream;

public class Main {
  static <V> Function<String, V> wrap(Function<String, ? extends V> f) {
    return f::apply;
  }

  static List<String> names(Object[] o) {
    return Arrays.stream(o).map(String::valueOf).collect(Collectors.toList());
  }

  static Function<String, List<List<String>>> nested(Function<String, Object[][]> f) {
    return f.andThen((Object[][] aa) -> aa != null
        ? Stream.of(aa).map(Main::names).collect(Collectors.toList())
        : Collections.emptyList());
  }

  public static void main(String[] args) {
    Function<String, List<String>> a = wrap(s -> s.isEmpty() ? Collections.emptyList() : Arrays.asList(s, s));
    System.out.println(a.apply("x") + " " + a.apply(""));
    Function<String, List<String>> b = wrap(s -> {
      return s.isEmpty() ? Collections.emptyList() : Collections.singletonList(s);
    });
    System.out.println(b.apply("y") + " " + b.apply(""));
    Function<String, List<List<String>>> n = nested(s -> s.isEmpty() ? null : new Object[][] {{s, 1}, {2}});
    System.out.println(n.apply("z") + " " + n.apply(""));
  }
}
