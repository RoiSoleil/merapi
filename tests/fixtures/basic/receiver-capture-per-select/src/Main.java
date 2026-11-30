import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.Objects;
import java.util.Optional;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.CompletionStage;
import java.util.function.BiFunction;
import java.util.function.Consumer;
import java.util.function.Function;
import java.util.function.UnaryOperator;
import java.util.stream.Collectors;
import java.util.stream.Stream;

public class Main {
  static class Wrapper<T> {
    final CompletableFuture<T> delegate;
    final T value;
    final Consumer<T> listener;

    Wrapper(T value) {
      this.value = value;
      this.delegate = CompletableFuture.completedFuture(value);
      this.listener = v -> System.out.println("listener " + v);
    }
  }

  static class Box<T> {
    T value;

    Box(T value) {
      this.value = value;
    }

    <R> R apply(Function<? super T, ? extends R> f) {
      return f.apply(value);
    }

    T get() {
      return value;
    }

    Box<T> self() {
      return this;
    }

    void put(T t) {
      value = t;
    }

    T touch(UnaryOperator<T> op) {
      value = op.apply(value);
      return value;
    }
  }

  static <T> Function<Throwable, T> ignoreErrors() {
    return t -> null;
  }

  static int allOf(Wrapper<?>... ws) {
    CompletableFuture<?>[] futures =
        Arrays.stream(ws).map(w -> w.delegate).toArray(CompletableFuture[]::new);
    return futures.length;
  }

  static List<Object> values(List<Wrapper<?>> ws) {
    return ws.stream().map(w -> w.value).collect(Collectors.toList());
  }

  static List<Object> listeners(List<List<Wrapper<?>>> groups) {
    List<Object> out = new ArrayList<>();
    groups.forEach(g -> g.stream().map(w -> w.listener).forEach(out::add));
    return out;
  }

  static int exceptionally(List<CompletableFuture<?>> futures) {
    return futures.stream().map(f -> f.exceptionally(ignoreErrors())).toArray(CompletableFuture[]::new).length;
  }

  static CompletionStage<?> compose(List<CompletionStage<?>> stages) {
    CompletionStage<?> ret = CompletableFuture.completedFuture(null);
    for (CompletionStage<?> stage : stages) {
      ret = ret.thenCompose(v -> {
        try {
          return stage.exceptionally(err -> null);
        } catch (RuntimeException e) {
          return CompletableFuture.completedFuture(null);
        }
      });
    }
    return ret;
  }

  static <R> Stream<? extends R> mapPartial(
      Stream<String> s, Function<? super String, ? extends Optional<? extends R>> mapper) {
    return s.map(value -> mapper.apply(value).orElse(null)).filter(Objects::nonNull);
  }

  static CompletableFuture<Void> all(
      List<String> hosts, BiFunction<String, Integer, CompletableFuture<?>> connect) {
    return CompletableFuture.allOf(hosts.stream()
        .map(h -> connect.apply(h, 1)
            .exceptionally(t -> {
              System.out.println(t);
              return null;
            }))
        .toArray(CompletableFuture[]::new));
  }

  static Object applied(Box<?> b) {
    return b.apply(x -> x);
  }

  static List<Object> mapped(List<Box<?>> boxes) {
    return boxes.stream().map(b -> b.apply(x -> x)).collect(Collectors.toList());
  }

  static Object touched(Box<?> b) {
    return b.touch(x -> x);
  }

  static List<Object> getters(List<Box<?>> boxes) {
    return boxes.stream().map(Box::get).collect(Collectors.toList());
  }

  static Object viaSelf(Box<?> b) {
    return b.self().apply(x -> x);
  }

  static Object supplied(Box<?> b) {
    return Optional.empty().or(() -> Optional.ofNullable(b.get())).map(x -> List.of(x)).orElseGet(() -> List.of());
  }

  static List<Object> boundRefs(List<Box<?>> boxes) {
    return boxes.stream().map(b -> Optional.<Object>empty().orElseGet(b::get))
        .collect(Collectors.toList());
  }

  public static void main(String[] args) throws Exception {
    List<Wrapper<?>> ws = List.of(new Wrapper<>("a"), new Wrapper<>(2));
    System.out.println(allOf(ws.toArray(new Wrapper<?>[0])));
    System.out.println(values(ws));
    for (Object l : listeners(List.of(ws))) {
      @SuppressWarnings("unchecked")
      Consumer<Object> c = (Consumer<Object>) l;
      c.accept("x");
    }
    System.out.println(exceptionally(List.of(CompletableFuture.completedFuture(1))));
    System.out.println(compose(List.of(CompletableFuture.completedFuture("s"))).toCompletableFuture().get());
    System.out.println(mapPartial(Stream.of("1", "", "3"), v -> v.isEmpty() ? Optional.empty() : Optional.of(v.length()))
        .collect(Collectors.toList()));
    all(List.of("a", "b"), (h, p) -> CompletableFuture.completedFuture(h + p)).join();
    List<Box<?>> boxes = List.of(new Box<>(1), new Box<>("two"));
    System.out.println(applied(boxes.get(0)) + " " + mapped(boxes) + " " + touched(boxes.get(1)));
    System.out.println(getters(boxes) + " " + viaSelf(boxes.get(1)));
    System.out.println(supplied(boxes.get(0)) + " " + boundRefs(boxes));
  }
}
