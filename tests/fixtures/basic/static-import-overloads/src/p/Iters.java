package p;

import java.util.Iterator;

class Iters {
  static <T> T find(Iterator<T> it) {
    return it.next();
  }

  static int size(String s) {
    return s.length();
  }
}
