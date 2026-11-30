import java.util.Optional;
import java.util.function.BiFunction;
import java.util.function.Function;
import java.util.function.IntFunction;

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
}
