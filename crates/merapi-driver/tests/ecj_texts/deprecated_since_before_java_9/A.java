class A {
  @SuppressWarnings("rawtypes")
  Object o = new java.util.Date(1, 2, 3);
  Object i = new Integer(1);
  void m() {
    Thread.currentThread().stop();
  }
}
