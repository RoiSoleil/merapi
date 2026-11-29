import java.util.ArrayList;
import java.util.List;

public class Main {
  interface UseList<T extends List<?>> {}

  interface Bound<E extends Enum<?>> {}

  static <T> T same(T t) {
    return t;
  }

  static UseList<? extends List<Enum<? extends Enum<?>>>> a(UseList<? extends List<Enum<?>>> arg) {
    return same(arg);
  }

  static Iterable<Enum<?>> b(List<Enum<? extends Enum<?>>> l) {
    return same(l);
  }

  static Iterable<Enum<? extends Enum<? extends Enum<?>>>> c(List<Enum<?>> l) {
    return same(l);
  }

  static List<Bound<? extends Enum<?>>> d(List<Bound<?>> l) {
    return same(l);
  }

  static List<Enum<? extends Enum<?>>> e(List<Enum<?>> l) {
    return l;
  }

  public static void main(String[] args) {
    List<Enum<?>> l = new ArrayList<>();
    l.add(Thread.State.NEW);
    System.out.println(e(l).get(0));
    System.out.println(c(l).iterator().next());
  }
}
