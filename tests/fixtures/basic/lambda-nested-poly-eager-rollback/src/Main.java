import java.util.Collections;
import java.util.List;
import java.util.Optional;
import java.util.function.Function;

public class Main {
  static class Validation<E, T> {
    final List<E> errors;
    final T value;

    Validation(List<E> errors, T value) {
      this.errors = errors;
      this.value = value;
    }

    <E2, T2> Validation<E2, T2> bimap(
        Function<? super List<E>, ? extends List<E2>> a, Function<? super T, ? extends T2> b) {
      return new Validation<>(a.apply(errors), b.apply(value));
    }

    public String toString() {
      return errors + " " + value;
    }
  }

  @SuppressWarnings("unchecked")
  static <E, T, U> Validation<E, Optional<U>> a(
      Optional<T> value, Function<? super T, ? extends Validation<? extends E, ? extends U>> mapper) {
    return value
        .map(t -> mapper.apply(t).bimap(es -> (List<E>) es, u -> Optional.of((U) u)))
        .orElse(null);
  }

  public static void main(String[] args) {
    Validation<String, Optional<Integer>> v =
        a(Optional.of("abc"), s -> new Validation<String, Integer>(Collections.emptyList(), s.length()));
    System.out.println(v);
    System.out.println(a(Optional.<String>empty(), s -> null));
  }
}
