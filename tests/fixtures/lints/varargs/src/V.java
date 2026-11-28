import java.util.*;
class V {
  @SafeVarargs static void a(String... s) {}
  @SafeVarargs final void b(int... s) {}
  @SafeVarargs private void c(Object... o) {}
  @SafeVarargs V(Integer... i) {}
  @SafeVarargs static <T> void d(T... t) {}
  @SafeVarargs static void e(List<String>... l) {}
  static <T> void f(T... t) {}
  @SafeVarargs static void g(String[]... s) {}
}
