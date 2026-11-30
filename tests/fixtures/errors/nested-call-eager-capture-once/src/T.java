import java.util.Collection;
import java.util.List;

class T {
  interface Matcher<M> {}

  static <M> M argThat(Matcher<M> matcher) {
    return null;
  }

  static <E> void both(Collection<E> a, Collection<E> b) {}

  static <E> void typed(Collection<E> a, E e) {}

  void wrong(Matcher<List<?>> matcher, Matcher<List<String>> strings) {
    both(argThat(matcher), argThat(matcher));
    typed(argThat(matcher), "x");
    List<Integer> l = argThat(strings);
  }
}
