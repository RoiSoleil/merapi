import java.util.Arrays;
import java.util.List;
import java.util.stream.Collectors;

public class Main {
  static <T> T any(Class<T> c) {
    return null;
  }

  static <T> String name(Class<T> c) {
    return c.getSimpleName();
  }

  public static void main(String[] args) {
    Class<?>[] types = {String.class, Integer.class};
    Object[] params = Arrays.stream(types).map(Main::any).toArray();
    System.out.println(params.length + " " + params[0]);
    List<String> names = Arrays.stream(types).map(Main::name).collect(Collectors.toList());
    System.out.println(names);
  }
}
