import java.util.List;
import java.util.Optional;
import java.util.Set;
import java.util.concurrent.CompletableFuture;
import java.util.function.BiFunction;
import java.util.function.Function;
import java.util.function.IntFunction;
import java.util.function.Supplier;
import java.util.stream.Collectors;
import java.util.stream.Stream;

class N {
  static <A> A[] toArray(IntFunction<A[]> g) {
    return g.apply(1);
  }

  static <X> void only2d(X[][] a) {}

  static void ints(Integer[] a) {}

  void arrays() {
    only2d(toArray(String[]::new));
    ints(toArray(String[]::new));
  }

  static class Codec {}

  abstract static class Builder<T, C extends Codec, B extends Builder<T, C, B>> {}

  static class Out<C extends Codec, T extends Out<C, T, B>, B extends Builder<T, C, B>> {
    Out(C c) {}
  }

  void fbounded() {
    Object o = new Out<>("text");
    Out<Codec, ?, ?> p = new Out<>(new Object());
  }

  static <T> T id(T t) {
    return t;
  }

  static int inc(int i) {
    return i;
  }

  void looseParams() {
    Optional<BiFunction<String, String, Integer>> r = Optional.of(Integer::sum);
    Function<Long, Integer> g = id(N::inc);
  }

  static <T> T get(Supplier<T> s) {
    return s.get();
  }

  void switches(List<String> xs, int k) {
    List<Integer> a = xs.stream().flatMap(e -> switch (e.length()) {
      case 0 -> Stream.of(e);
      default -> Stream.empty();
    }).toList();
    Optional<Boolean> b = Optional.of("x").flatMap(v -> switch (v) {
      case "A" -> Optional.of(1);
      default -> Optional.empty();
    });
    Integer c = get(() -> switch (k) {
      case 0 -> {
        yield "a";
      }
      default -> 2;
    });
  }

  interface Msg<T> {}

  void wildcardReturns(List<String> ids, List<Msg<?>> msgs) {
    List<Msg<String>> a = ids.stream()
        .map(id -> msgs.stream().findFirst().orElseThrow(() -> new IllegalStateException(id)))
        .collect(Collectors.toList());
    Msg<String> b = msgs.stream().findFirst().orElseThrow(IllegalStateException::new);
    List<Msg<?>> c = ids.stream().map(id -> msgs.stream().findFirst().orElse(null)).collect(Collectors.toList());
  }

  interface Sup<T> {
    T get();
  }

  static <T> T call(Sup<T> s) {
    return s.get();
  }

  static void takesInt(int i) {}

  void primitiveTargets() {
    long a = call(() -> "s");
    int b = call(() -> 2L);
    takesInt(call(() -> 2.0));
    long c = call(() -> 3);
  }

  record Pair<A, B>(A a, B b) {
    static <A, B> Pair<A, B> of(A a, B b) {
      return new Pair<>(a, b);
    }
  }

  interface Entries<K, V> {
    default <R> R both(BiFunction<? super K, ? super V, R> f) {
      return null;
    }
  }

  static <K extends Comparable<? super K>, V> Entries<K, V> entries() {
    return new Entries<K, V>() {};
  }

  void uninferredArguments() {
    Pair<String, String> p = entries().both((k, v) -> Pair.of(k, k));
    Integer i = entries().both((k, v) -> k);
  }

  interface Dto {}

  interface Work {}

  static class Module<T, U extends Dto> {}

  static class WorkModule<T extends Work, U extends Dto> extends Module<T, U> {}

  static class TextModule<T extends CharSequence, U extends Dto> extends Module<T, U> {}

  static class Conv<T, U extends Dto> {
    Conv(Set<? extends Module<? extends T, ? extends U>> modules) {}
  }

  static int countWork(Set<? extends Module<? extends Work, ? extends Dto>> modules) {
    return modules.size();
  }

  void capturedWildcardBounds(Set<TextModule<?, ?>> texts, Set<WorkModule<?, ?>> works) {
    Conv<Work, Dto> a = new Conv<>(texts);
    int b = countWork(texts);
    Conv<String, Dto> c = new Conv<>(works);
  }

  void capturedReceivers(List<String> hosts, Function<String, CompletableFuture<?>> connect) {
    List<CompletableFuture<String>> a = hosts.stream()
        .map(h -> connect.apply(h).exceptionally(t -> null))
        .toList();
    List<CompletableFuture<?>> b = hosts.stream()
        .map(h -> connect.apply(h).exceptionally(t -> null))
        .collect(Collectors.toList());
  }
}
