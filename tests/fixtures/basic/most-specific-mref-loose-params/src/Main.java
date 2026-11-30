import java.util.HashMap;
import java.util.Map;

public class Main {
  interface Feature {
    void accept(String name, boolean value) throws Exception;
  }

  interface Property {
    void accept(String name, Object value) throws Exception;
  }

  interface IntObjectToInt<T> {
    int apply(int acc, T each);
  }

  interface LongObjectToLong<T> {
    long apply(long acc, T each);
  }

  interface Function2<A, B, R> {
    R apply(A a, B b);
  }

  static final Map<String, Object> SETTINGS = new HashMap<>();

  static void setProperty(String name, Object value) {
    SETTINGS.put(name, value);
  }

  static String trySet(Feature f, String name, boolean value) throws Exception {
    f.accept(name, value);
    return "feature";
  }

  static String trySet(Property p, String name, Object value) throws Exception {
    p.accept(name, value);
    return "property";
  }

  static int injectInto(int seed, IntObjectToInt<? super Integer> f) {
    return f.apply(seed, 5);
  }

  static long injectInto(long seed, LongObjectToLong<? super Integer> f) {
    return f.apply(seed, 7);
  }

  static <V> V injectInto(V seed, Function2<? super V, ? super Integer, ? extends V> f) {
    return f.apply(seed, 9);
  }

  public static void main(String[] args) throws Exception {
    System.out.println(trySet(Main::setProperty, "a", true));
    System.out.println(trySet(Main::setProperty, "b", "x"));
    System.out.println(SETTINGS.get("a") + " " + SETTINGS.get("b"));
    Integer value = injectInto(0, Integer::max);
    System.out.println(value);
  }
}
