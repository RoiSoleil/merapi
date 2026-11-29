import java.io.IOException;
import java.util.function.Function;
import java.util.function.Supplier;

public class Main {
  interface Th<R, E extends Exception> {
    R get() throws E;
  }

  static <R, E extends Exception> R run(Th<R, E> t) throws E {
    return t.get();
  }

  static <W> String wrap(W w) {
    return "wrapped " + w;
  }

  @SuppressWarnings("unchecked")
  static <Y> Y readG(boolean fail) throws IOException {
    if (fail) {
      throw new IOException("boom");
    }
    return (Y) "data";
  }

  static Function<String, Integer> pick(boolean flag) {
    Supplier<Function<String, Integer>> s = () -> flag ? x -> x.length() : x -> -1;
    return s.get();
  }

  public static void main(String[] args) {
    try {
      System.out.println(run(() -> wrap(readG(false))));
      System.out.println(run(() -> wrap(readG(true))));
    } catch (IOException e) {
      System.out.println("caught " + e.getMessage());
    }
    System.out.println(pick(true).apply("abc") + " " + pick(false).apply("abc"));
  }
}
