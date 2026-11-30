import java.util.function.Function;
import java.util.function.Supplier;

public class A {
  String name() {
    return "a";
  }

  static String fixed() {
    return "b";
  }

  static void run(Supplier<String> s) {}

  static void apply(Function<A, String> f) {}

  void m() {
    run(A::name);
    apply(A::fixed);
    run(this::fixed);
  }
}
