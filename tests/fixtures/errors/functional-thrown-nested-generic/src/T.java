import java.io.IOException;
import java.util.function.Supplier;

class T {
  static class Opt<V> {
    V v;

    public <X extends Throwable> V orElseThrow(Supplier<? extends X> s) throws X {
      return v;
    }
  }

  interface BiFn<A, B, R, X extends Throwable> {
    R apply(A a, B b) throws X;
  }

  static <A, B, R, X extends Throwable> R direct(BiFn<A, B, R, X> f, A a, B b) throws X {
    return f.apply(a, b);
  }

  interface Th<R, E extends Exception> {
    R get() throws E;
  }

  static <R, E extends Exception> R run(Th<R, E> t) throws E {
    return t.get();
  }

  static <W> String wrap(W w) {
    return "";
  }

  static <Y> Y readG() throws IOException {
    return null;
  }

  void viaReference(Opt<String> o, Supplier<Exception> s) {
    direct(Opt<String>::orElseThrow, o, s);
  }

  void viaLambda(Opt<String> o, Supplier<Exception> s) {
    direct((x, y) -> x.orElseThrow(y), o, s);
  }

  void viaPolyArgument() {
    String s = run(() -> wrap(readG()));
  }

  static <X extends Exception> String th2(Class<X> c) throws X {
    return "";
  }

  interface Act<E extends Exception> {
    void run() throws E;
  }

  static <E extends Exception> void go(Act<E> a) throws E {}

  void viaVoidNestedPoly() {
    go(() -> wrap(th2(IOException.class)));
  }

  void viaVoidBody() {
    Runnable r = () -> wrap(readG());
  }
}
