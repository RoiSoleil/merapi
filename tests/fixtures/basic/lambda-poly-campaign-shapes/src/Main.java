import java.util.Objects;
import java.util.concurrent.CompletableFuture;
import java.util.function.Function;
import java.util.function.Supplier;

public class Main {
  static class Res<R> {
    final R value;

    Res(R value) {
      this.value = value;
    }

    static <R> CompletableFuture<Res<R>> nullFuture() {
      return CompletableFuture.completedFuture(new Res<>(null));
    }

    public String toString() {
      return "Res(" + value + ")";
    }
  }

  static <R> CompletableFuture<Res<R>> post(Res<R> r) {
    return CompletableFuture.completedFuture(new Res<>(r.value));
  }

  static <R> String compose(CompletableFuture<Res<R>> start) {
    return start.thenCompose(r -> r.value == null ? Res.nullFuture() : post(r)).join().toString();
  }

  static class Mono<T> {
    final T value;

    Mono(T value) {
      this.value = value;
    }

    static <T> Mono<T> empty() {
      return new Mono<>(null);
    }

    static <T> Mono<T> defer(Supplier<? extends Mono<? extends T>> s) {
      return new Mono<>(s.get().value);
    }

    Mono<T> switchIfEmpty(Mono<? extends T> other) {
      return value != null ? this : new Mono<>(other.value);
    }
  }

  static Mono<String> connect(Mono<String> first, int k) {
    return first.switchIfEmpty(Mono.defer(() -> k == 1 ? new Mono<>("second") : Mono.empty()));
  }

  static class Ctx<C extends Ctx<C>> {
    Object root;

    @SuppressWarnings("unchecked")
    C withRoot(Object v) {
      root = v;
      return (C) this;
    }
  }

  static class Builder<C extends Ctx<C>> {
    final Function<Builder<C>, C> provider;

    Builder(Function<Builder<C>, C> provider) {
      this.provider = provider;
    }

    Object getRoot() {
      return "root";
    }

    C build() {
      return provider.apply(this);
    }
  }

  static <C extends Ctx<C>> Builder<C> builder(Builder<C> existing) {
    return Objects.requireNonNullElseGet(existing, () -> new Builder<>(b -> {
      Ctx<C> context = new Ctx<>();
      return context.withRoot(b.getRoot());
    }));
  }

  static final class Plain extends Ctx<Plain> {}

  public static void main(String[] args) {
    System.out.println(compose(CompletableFuture.completedFuture(new Res<>("a"))));
    System.out.println(compose(CompletableFuture.completedFuture(new Res<String>(null))));
    System.out.println(connect(Mono.empty(), 1).value + " " + connect(Mono.empty(), 2).value);
    Builder<Plain> b = builder(null);
    System.out.println(b.getRoot() + " " + (b.provider != null));
  }
}
