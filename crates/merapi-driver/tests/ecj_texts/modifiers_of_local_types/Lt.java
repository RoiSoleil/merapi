class Lt {
  void m(int q) {
    static enum E { A }
    private interface I { }
    static record R(int a) { }
    public record Q(int a) { }
    final enum F { A }
    final interface J { }
    strictfp enum G { A }
    abstract interface K { }
    final record S(int a) { }
    { transient enum H { A } }
    switch (q) {
      case 1: volatile interface L { }
    }
    Runnable r = () -> { protected enum M { A } };
    int wrong = "";
  }
}
