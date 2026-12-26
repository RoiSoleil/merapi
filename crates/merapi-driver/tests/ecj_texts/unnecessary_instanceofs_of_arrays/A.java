import java.io.Serializable;
class A {
  boolean a(String[] a, int[][] b, boolean c) {
    return a instanceof Serializable || a instanceof Cloneable || a instanceof Object || b instanceof Cloneable[]
      || b instanceof Object[] || a instanceof CharSequence[] || (c ? "a" : 1) instanceof Serializable;
  }
}
