package p;

import java.util.ArrayList;
import java.util.List;

class Firsts {
  static <E> List<E> asList(E first, E[] rest) {
    List<E> out = new ArrayList<>();
    out.add(first);
    for (E e : rest) {
      out.add(e);
    }
    return out;
  }

  static <T> T find(Iterable<T> it) {
    return it.iterator().next();
  }
}
