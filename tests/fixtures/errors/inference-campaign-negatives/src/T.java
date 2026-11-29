import java.util.Collections;
import java.util.Comparator;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.TreeSet;
import java.util.function.BiConsumer;
import java.util.function.Function;
import java.util.function.Supplier;

class T {
  static <A> void same(List<A> a, List<A> b) {}

  static void use(BiConsumer<List<?>, List<?>> f) {}

  void distinctParamCaptures() {
    BiConsumer<List<?>, List<?>> f = T::same;
    use(T::same);
  }

  static <V> Function<String, V> wrap(Function<String, ? extends V> f) {
    return null;
  }

  void conditionalBranches() {
    Function<String, List<String>> a = wrap(s -> s.isEmpty() ? Collections.emptyList() : 1);
  }

  static <C> C id(Supplier<C> s) {
    return s.get();
  }

  void deferredAfterTarget() {
    TreeSet<String> t = id(() -> new TreeSet<>(Comparator.comparing(List::size)));
  }

  interface Value {}

  static Optional<? extends Value> get(Map<String, ? extends Value> values) {
    return Optional.empty();
  }

  void capturedReturn(Optional<Map<String, Value>> m) {
    Optional<String> s = m.flatMap(x -> get(x));
  }

  static <X> X any(Class<X> c) {
    return null;
  }

  void mrefParamCapture(Class<?>[] types) {
    String[] names = java.util.Arrays.stream(types).map(T::any).toArray(String[]::new);
    List<String> l = java.util.Arrays.stream(types).map(T::any).collect(java.util.stream.Collectors.toList());
  }
}
