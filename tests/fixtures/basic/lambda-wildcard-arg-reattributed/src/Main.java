import java.util.Arrays;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Set;
import java.util.stream.Collectors;

public class Main {
  static class G<T> {
    final Class<T> type;

    G(Class<T> type) {
      this.type = type;
    }

    public String toString() {
      return "G(" + type.getSimpleName() + ")";
    }
  }

  static class Conf {
    public String toString() {
      return "conf";
    }
  }

  static class SubConf extends Conf {
    public SubConf() {}
  }

  static <T> G<T> type(Class<T> type, Class<?>... cs) {
    return new G<>(type);
  }

  static <T> T make(Class<T> c, Object... args) throws ReflectiveOperationException {
    return c.getDeclaredConstructor().newInstance();
  }

  static List<G<?>> components(Class<?>... cs) {
    return Arrays.stream(cs).map(c -> type(c)).collect(Collectors.toList());
  }

  @SafeVarargs
  static <T> Object[] oneOf(Class<? extends T>... rest) {
    return Arrays.stream(rest).map(t -> type(t)).toArray(G[]::new);
  }

  static String describe(Set<Class<? extends Conf>> types) {
    return types.stream()
        .map(clazz -> {
          try {
            return make(clazz);
          } catch (ReflectiveOperationException e) {
            throw new RuntimeException(String.format("'%s'", clazz));
          }
        })
        .map(Object::toString)
        .collect(Collectors.joining(","));
  }

  public static void main(String[] args) {
    System.out.println(components(String.class, Integer.class));
    System.out.println(Arrays.toString(oneOf(Long.class, Short.class)));
    Set<Class<? extends Conf>> confs = new LinkedHashSet<>();
    confs.add(Conf.class);
    confs.add(SubConf.class);
    System.out.println(describe(confs));
  }
}
