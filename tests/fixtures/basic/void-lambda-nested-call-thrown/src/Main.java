import java.io.IOException;

public class Main {
  interface Act<E extends Exception> {
    void run() throws E;
  }

  static <E extends Exception> void go(Act<E> a) throws E {
    a.run();
  }

  static <W> W pass(W w) {
    return w;
  }

  static <X extends Exception> String th(Class<X> c, boolean fail) throws X, IOException {
    if (fail) {
      throw new IOException("io");
    }
    return c.getSimpleName();
  }

  static <X extends Exception> String th2(Class<X> c) throws X {
    return c.getSimpleName();
  }

  static void exact() throws IOException {
    go(() -> pass(th2(IOException.class)));
  }

  static void quiet() throws IOException {
    go(() -> pass(th(IllegalStateException.class, false)));
  }

  static void loud() throws IOException {
    go(() -> pass(th(IllegalStateException.class, true)));
  }

  public static void main(String[] args) {
    try {
      exact();
      quiet();
      System.out.println("quiet done");
      loud();
    } catch (IOException e) {
      System.out.println("caught " + e.getMessage());
    }
  }
}
