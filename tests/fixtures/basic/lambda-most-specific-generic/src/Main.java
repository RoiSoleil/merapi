import java.util.concurrent.Callable;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.Future;
import java.util.function.Function;

interface AsyncCallable<V> {
  Future<V> call() throws Exception;
}

interface AsyncFunction<I, O> {
  Future<O> apply(I input) throws Exception;
}

public class Main {
  static <V> String create(Callable<V> c) {
    return "callable";
  }

  static <V> String create(AsyncCallable<V> c) {
    return "async callable";
  }

  static <I, O> String spy(Function<I, O> f) {
    return "function";
  }

  static <X extends Throwable, V> String spy(AsyncFunction<X, V> f) {
    return "async function";
  }

  static Future<Integer> future() {
    return CompletableFuture.completedFuture(1);
  }

  public static void main(String[] args) {
    Exception e = new Exception();
    System.out.println(create(() -> {
      throw e;
    }));
    System.out.println(create(() -> future()));
    System.out.println(spy((Throwable t) -> future()));
  }
}
