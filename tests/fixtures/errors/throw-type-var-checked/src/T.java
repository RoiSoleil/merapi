import java.util.function.Supplier;

class T {
  static <X extends Exception> void raise(X x) {
    throw x;
  }

  void get(Supplier<? extends Exception> s) {
    throw s.get();
  }

  <X extends Exception & Runnable> void run(X x) {
    throw x;
  }
}
