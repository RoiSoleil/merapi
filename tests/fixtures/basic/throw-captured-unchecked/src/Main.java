import java.util.function.Supplier;

public class Main {
  final Supplier<? extends RuntimeException> supplier;

  Main(Supplier<? extends RuntimeException> supplier) {
    this.supplier = supplier;
  }

  void fail() {
    throw supplier.get();
  }

  static <X extends IllegalStateException> void raise(X x) {
    throw x;
  }

  static <X extends RuntimeException & Runnable> void run(X x) {
    throw x;
  }

  public static void main(String[] args) {
    try {
      new Main(() -> new IllegalArgumentException("supplied")).fail();
    } catch (IllegalArgumentException e) {
      System.out.println(e.getMessage());
    }
    try {
      raise(new IllegalStateException("raised"));
    } catch (IllegalStateException e) {
      System.out.println(e.getMessage());
    }
  }
}
