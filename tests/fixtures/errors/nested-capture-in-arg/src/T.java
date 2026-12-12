import java.util.List;

class T {
  static class Pair<A, B> {}

  static <T> Pair<List<T>, T> pickSelf(List<T> a) {
    return null;
  }

  static <T> Pair<List<T>, String> pickString(List<T> a) {
    return null;
  }

  static <T, U> Pair<List<T>, List<U>> pickPair(List<T> a, List<U> b) {
    return null;
  }

  static <E> void bothSelf(Pair<List<E>, E> p, Pair<List<E>, E> q) {}

  static <E> void bothString(Pair<List<E>, String> p, Pair<List<E>, String> q) {}

  static <E, F> void bothPair(Pair<List<E>, List<F>> p, Pair<List<E>, List<F>> q) {}

  void t(List<?> a, List<?> b, List<?> c, List<?> d) {
    bothSelf(pickSelf(a), pickSelf(b));
    bothString(pickString(a), pickString(b));
    bothPair(pickPair(a, b), pickPair(c, d));
  }
}
