import java.util.List;

class T {
  interface Matcher<M> {}

  static <M> M argThat(Matcher<M> matcher) {
    return null;
  }

  static <T> List<T> pick(List<T> a) {
    return a;
  }

  static <E> void both(List<E> a, List<E> b) {}

  static <E> void take(List<E> a, E e) {}

  void t(Matcher<List<?>> matcher, List<?> a, List<?> b) {
    both(pick(a), pick(b));
    take(pick(a), argThat(matcher));
    take(argThat(matcher), pick(b));
  }
}
