import java.util.List;

class T {
  enum E {
    A
  }

  interface Bound<X extends Enum<?>> {}

  List<Enum<? extends Enum<?>>> a(List<E> l) {
    return l;
  }

  List<Bound<? extends E>> b(List<Bound<?>> l) {
    return l;
  }

  List<Enum<?>> c(List<Enum<? extends E>> l) {
    return l;
  }
}
