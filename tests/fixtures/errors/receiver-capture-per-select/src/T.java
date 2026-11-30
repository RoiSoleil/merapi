import java.util.List;
import java.util.Optional;
import java.util.concurrent.CompletableFuture;
import java.util.function.Function;
import java.util.stream.Collectors;

class T {
  static class Box<E> {
    E value;
    Box<E> next;

    E get() {
      return value;
    }

    Box<E> self() {
      return this;
    }

    void put(E e) {
      value = e;
    }
  }

  void fields(Box<?> b) {
    b.value = b.value;
  }

  void superField(Box<? super Integer> b, Box<?> a, Box<?> c) {
    b.value = "s";
    a.value = c.value;
    b.value = 1;
  }

  void methods(Box<?> b) {
    b.value = b.get();
  }

  void chained(Box<?> b) {
    b.self().put(b.get());
    b.self().put(b.self().get());
  }

  void lambda(List<Box<?>> boxes) {
    boxes.forEach(x -> x.value = x.next.value);
  }

  Function<Box<?>, Object> twice() {
    return x -> {
      x.next.value = x.get();
      return x.value;
    };
  }

  List<Object> boundRefs(List<Box<?>> boxes) {
    return boxes.stream().map(b -> Optional.of(b).map(Box::self).map(x -> x.get()).orElseGet(b::get))
        .collect(Collectors.toList());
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
