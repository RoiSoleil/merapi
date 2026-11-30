import java.util.Arrays;
import java.util.function.IntFunction;

public class Main {
  static <T> String f(T[][] a) {
    return "2d";
  }

  static <T> String f(T[] a) {
    return "1d " + a.getClass().getSimpleName();
  }

  static <A> A[] toArray(IntFunction<A[]> g) {
    return g.apply(1);
  }

  static <T> String g(T[][] a) {
    return "2d";
  }

  static <T> String g(T a) {
    return "any";
  }

  public static void main(String[] args) {
    System.out.println(f(toArray(String[]::new)));
    System.out.println(f(toArray(int[][]::new)));
    Object[] actual = {"a", 1};
    System.out.println(f(Arrays.stream(actual).map(String::valueOf).toArray(String[]::new)));
    System.out.println(g(toArray(Integer[]::new)));
  }
}
