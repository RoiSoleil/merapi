import java.util.concurrent.Callable;
import java.util.function.Supplier;

public class Main {
  static class Opt<T> {
    final T v;

    Opt(T v) {
      this.v = v;
    }

    public <X extends Throwable> T orElseThrow(Supplier<? extends X> s) throws X {
      if (v == null) {
        throw s.get();
      }
      return v;
    }
  }

  interface BiFn<T, U, R, X extends Throwable> {
    R apply(T t, U u) throws X;
  }

  static <P, Q, R, X extends Throwable> Callable<R> call(BiFn<P, Q, R, X> f, P a, Q b) {
    return () -> {
      try {
        return f.apply(a, b);
      } catch (Exception e) {
        throw e;
      } catch (Throwable t) {
        throw new RuntimeException(t);
      }
    };
  }

  static <P, Q, R, X extends Throwable> R direct(BiFn<P, Q, R, X> f, P a, Q b) throws X {
    return f.apply(a, b);
  }

  public static void main(String[] args) throws Exception {
    Supplier<Exception> s = () -> new Exception("missing");
    Opt<String> some = new Opt<>("value");
    Opt<String> none = new Opt<>(null);
    System.out.println(call(Opt<String>::orElseThrow, some, s).call());
    System.out.println(call((Opt<String> x, Supplier<Exception> y) -> x.orElseThrow(y), some, s).call());
    System.out.println(call((x, y) -> x.orElseThrow(y), some, s).call());
    try {
      direct(Opt<String>::orElseThrow, none, s);
    } catch (Exception e) {
      System.out.println("caught " + e.getMessage());
    }
  }
}
