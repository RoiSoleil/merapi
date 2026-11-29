package p;

import java.util.Collection;

class Statics {
  static int size(Collection<?> c) {
    return c.size();
  }

  static String hidden(String s) {
    return "base " + s;
  }

  static class Sub extends Statics {
    static String hidden(String s) {
      return "sub " + s;
    }
  }
}
