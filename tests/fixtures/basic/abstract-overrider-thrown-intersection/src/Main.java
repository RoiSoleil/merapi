public class Main {
  static class E1 extends Exception {}

  interface I1 {
    void m() throws E1;
  }

  interface I2 {
    void m();
  }

  abstract static class K implements I1 {
    public abstract void m() throws E1;
  }

  abstract static class J extends K implements I2, I1 {}

  static final class Impl extends J {
    public void m() {
      System.out.println("m");
    }
  }

  static void call(J j) {
    j.m();
  }

  public static void main(String[] args) {
    call(new Impl());
  }
}
