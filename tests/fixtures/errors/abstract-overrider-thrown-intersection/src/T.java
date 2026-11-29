class T {
  static class E1 extends Exception {}

  interface I1 {
    void m() throws E1;
  }

  abstract static class K implements I1 {
    public abstract void m() throws E1;
  }

  abstract static class J extends K implements I1 {}

  void call(J j, K k) {
    j.m();
    k.m();
  }
}
