class A {
  private abstract static class T {
    public int g() {
      return 0;
    }
    void hidden() {
    }
    static void s() {
    }
  }
  public class U extends T {
    void hidden() {
    }
  }
  private static class V {
    public int g() {
      return 0;
    }
  }
  private static class W extends V {
  }
  Object o = new W();
}
