class A {
  static final char[] K = { 'a' };
  char[] f() { return K; }
  void m(char[] c, String s, char[][] d, int[] i, Character[] w) {
    String t = "" + c;
    t = c + s;
    t = s + c + s + (c) + 1;
    t += c;
    t = s + d + i + w + d[0];
    t = s + f() + K;
    t = "a" + "b" + c + "d" + (s + c);
    Object o = c + "x" + null;
    t = s + (Object) c + String.valueOf(c);
    assert t == null : c;
    boolean b = (c + "") == null;
  }
  @SuppressWarnings("all") String n(char[] c) { return "" + c; }
}
