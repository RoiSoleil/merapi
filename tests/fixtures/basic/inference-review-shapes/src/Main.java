import java.io.IOException;
import java.util.List;
import java.util.concurrent.CompletableFuture;
import java.util.function.BiFunction;
import java.util.function.Function;
import java.util.function.Supplier;

public class Main {
  interface ThrowingSupplier<T, E extends Exception> {
    T get() throws E;
  }

  static <T, E extends Exception> T inner(ThrowingSupplier<T, E> s) throws E {
    return s.get();
  }

  static String outer(int i) {
    return "int " + i;
  }

  static String outer(long l) {
    return "long " + l;
  }

  static String run(boolean fail) throws IOException {
    return outer(inner(() -> {
      if (fail) {
        throw new IOException("x");
      }
      return 4;
    }));
  }

  static String readFile() throws IOException {
    return "file";
  }

  static <T> T readAny(T t) throws IOException {
    return t;
  }

  static String switchThrows(int k, boolean generic) {
    try {
      if (generic) {
        return inner(() -> switch (k) {
          case 1 -> readAny("g");
          default -> List.of("y").get(0);
        });
      }
      return inner(() -> switch (k) {
        case 1 -> readFile();
        default -> "x";
      });
    } catch (IOException e) {
      return "io";
    }
  }

  static <T> String m(Supplier<T> s, List<? extends T> l) {
    return "m" + s.get() + l;
  }

  static <T> T q(List<T> l, T t) {
    return l.isEmpty() ? t : l.get(0);
  }

  static <T> List<T> wrap(Function<T, T> f) {
    return List.of();
  }

  static CompletableFuture<Void> all(List<String> hosts, BiFunction<String, Integer, CompletableFuture<?>> connect) {
    return CompletableFuture.allOf(hosts.stream()
        .map(h -> connect.apply(h, 1)
            .exceptionally(t -> {
              System.out.println(t);
              return null;
            }))
        .toArray(CompletableFuture[]::new));
  }

  public static void main(String[] args) throws IOException {
    System.out.println(run(false));
    System.out.println(switchThrows(1, false) + switchThrows(2, false) + switchThrows(1, true) + switchThrows(2, true));
    int k = args.length + 1;
    System.out.println(m(() -> "", switch (k) {
      case 1 -> List.of();
      default -> List.of(1);
    }));
    String a = q(switch (k) {
      case 1 -> wrap(x -> x);
      default -> List.of();
    }, "s");
    String b = q(k == 1 ? wrap(x -> x) : List.of(), "c");
    System.out.println(a + b);
    all(List.of("a", "b"), (h, p) -> CompletableFuture.completedFuture(h + p)).join();
    System.out.println("done");
  }
}
