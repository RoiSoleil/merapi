import java.util.Collection;
import java.util.List;

public class Main {
  interface Matcher<T> {}

  static <T> T argThat(Matcher<T> matcher) {
    return null;
  }

  static <T> T eq(T value) {
    return value;
  }

  static <E> void load(Collection<E> ids) {
    System.out.println("load " + ids);
  }

  static <E> String load(Collection<E> ids, boolean deep, String name) {
    return "load " + ids + " " + deep + " " + name;
  }

  static <E> String load(String key, boolean deep, String name) {
    return "key " + key;
  }

  static void test(Matcher<List<?>> matcher) {
    load(argThat(matcher));
    System.out.println(load(argThat(matcher), eq(true), eq("n")));
  }

  public static void main(String[] args) {
    test(new Matcher<List<?>>() {});
  }
}
