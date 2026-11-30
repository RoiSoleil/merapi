import java.util.Arrays;
import java.util.Collections;
import java.util.List;
import java.util.Objects;
import java.util.function.Function;
import java.util.stream.Collectors;

public class Main {
  static class Base {}

  static class Derived extends Base {}

  String toSql(Class<Base> c) {
    return c.getSimpleName();
  }

  static int width(List<String> names) {
    return names.size();
  }

  String build(Object criterion) {
    return Arrays.stream((Class[]) criterion)
        .map(this::toSql)
        .filter(Objects::nonNull)
        .collect(Collectors.joining(" union all "));
  }

  @SuppressWarnings({"rawtypes", "unchecked"})
  static int total(List[] lists) {
    return Arrays.stream(lists).map(Main::width).mapToInt(Integer::intValue).sum();
  }

  @SuppressWarnings("unchecked")
  String direct(Class raw) {
    Function<Class, String> f = this::toSql;
    return f.apply(raw);
  }

  public static void main(String[] args) {
    Main m = new Main();
    System.out.println(m.build(new Class[] {Base.class, Derived.class}));
    System.out.println(total(new List[] {Collections.singletonList("a"), Arrays.asList("b", "c")}));
    System.out.println(m.direct(Derived.class));
  }
}
