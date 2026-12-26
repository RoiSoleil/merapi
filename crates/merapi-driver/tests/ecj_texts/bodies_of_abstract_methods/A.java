class A {
  interface K {
    int x() {
      return "";
    }
  }
  abstract class Z {
    abstract int y() {
      int unused = 1;
      return "";
    }
    native int z() {
      return "";
    }
  }
}
