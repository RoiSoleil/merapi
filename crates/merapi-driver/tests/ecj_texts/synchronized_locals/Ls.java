class Ls {
  void m() {
    synchronized int n = 1;
    synchronized (this) { n++; }
    synchronized class C { }
    { synchronized final String s = null; }
    for (synchronized int i = 0; i < 3; i++) { }
  }
}
