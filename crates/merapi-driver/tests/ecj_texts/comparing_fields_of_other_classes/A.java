class A {
  java.io.InputStream in;
  static int count;
  int size;
  boolean other(A o) {
    return System.in != in || o.size == size || in == System.in;
  }
  boolean same() {
    return System.in == java.lang.System.in || size == this.size || A.count == count;
  }
}
