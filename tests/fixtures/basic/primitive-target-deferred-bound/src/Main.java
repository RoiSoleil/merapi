import java.util.concurrent.Callable;

public class Main {
  interface JdbcSupplier<T> {
    T get() throws Exception;
  }

  interface VoidCallable {
    void call() throws Exception;
  }

  static class Retry implements Callable<Integer> {
    public Integer call() {
      return 1;
    }
  }

  static class Statement {
    int getUpdateCount() {
      return 7;
    }
  }

  static <T> T invoke(String op, JdbcSupplier<T> s) throws Exception {
    return s.get();
  }

  static <T> T eventually(int timeout, Callable<T> eval, Callable<Integer> retry) throws Exception {
    return eval.call();
  }

  static void eventually(int timeout, VoidCallable eval, Callable<Integer> retry) throws Exception {
    eval.call();
  }

  static long twice(long v) {
    return 2 * v;
  }

  static long read(Statement statement) throws Exception {
    return invoke("count", statement::getUpdateCount);
  }

  public static void main(String[] args) throws Exception {
    long result = eventually(10, () -> 3, new Retry());
    double d = invoke("d", () -> 2);
    System.out.println(result + " " + d + " " + read(new Statement()));
    System.out.println(twice(invoke("nested", () -> 21)));
    long fromRef = invoke("ref", new Statement()::getUpdateCount);
    System.out.println(fromRef);
  }
}
