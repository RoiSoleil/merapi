import java.util.*;
import java.util.function.*;
class A {
  static int s(List<String> l) { return 1; }
  static <T> T g(T t, List<String> l) { return t; }
  static int v(List<String>... l) { return 1; }
  static int u(Supplier<List<String>> l) { return 1; }
  A(List<String> l) { }
  int m(boolean b, int k) {
    s(b ? new ArrayList() : List.of("x"));
    s((b ? (new ArrayList()) : List.of("x")));
    s(b ? new ArrayList() : new ArrayList());
    s(b ? new ArrayList() : null);
    s(switch (k) { case 1 -> new ArrayList(); default -> null; });
    s(switch (k) { case 1 -> { yield new ArrayList(); } default -> null; });
    s(b ? null : b ? new ArrayList() : null);
    u(() -> new ArrayList());
    u(() -> { return new ArrayList(); });
    u(() -> b ? new ArrayList() : null);
    u(b ? () -> new ArrayList() : null);
    u(ArrayList::new);
    new A(b ? new ArrayList() : null);
    new A(new ArrayList());
    g(1, b ? new ArrayList() : null);
    v(b ? new ArrayList() : null, null);
    s((List) null);
    List<String> z = b ? new ArrayList() : null;
    z = b ? new ArrayList() : null;
    Supplier<List<String>> q = () -> b ? new ArrayList() : null;
    Supplier<List<String>> r = () -> new ArrayList();
    g(b ? new ArrayList() : null, null).size();
    return s(b ? g(new ArrayList(), null) : null);
  }
  List<String> w(boolean b) { return b ? new ArrayList() : null; }
}
