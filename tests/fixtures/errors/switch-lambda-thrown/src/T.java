import java.io.IOException;
import java.util.List;

class T {
  interface TSup<R, E extends Exception> {
    R get() throws E;
  }

  static <R, E extends Exception> R inner(TSup<R, E> s) throws E {
    return s.get();
  }

  static String readIt() throws IOException {
    return "";
  }

  static <X> X readAny(X x) throws IOException {
    return x;
  }

  void switchThrown(int k) {
    String a = inner(() -> switch (k) {
      case 1 -> readIt();
      default -> "x";
    });
    String b = inner(() -> switch (k) {
      case 1 -> readAny("g");
      default -> List.of("y").get(0);
    });
    String c = inner(() -> switch (k) {
      case 1 -> "z";
      default -> {
        if (k > 3) {
          throw new IOException();
        }
        yield "w";
      }
    });
  }
}
