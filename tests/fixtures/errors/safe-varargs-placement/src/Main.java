import java.util.*;
class Main<T> {
    @SafeVarargs static void a(String[] x) { }
    @SafeVarargs void b(List<String>... x) { }
    @SafeVarargs final void c(List<String>... x) { }
    @SafeVarargs private void d(List<String>... x) { }
    @SafeVarargs Main(T... x) { }
    @SafeVarargs static void e(String... x) { }
    @SafeVarargs static <Q> void f(Q... x) { }
    @SafeVarargs static void g() { }
    @SafeVarargs public void h(int... x) { }
    @SafeVarargs Main(int i) { }
}
interface S2 { @SafeVarargs void a(List<String>... x); @SafeVarargs default void b(List<String>... x) { } @SafeVarargs static void c(List<String>... x) { } @SafeVarargs private void d(List<String>... x) { } }
record S3(List<String>... x) { @SafeVarargs S3 { } }
record S4(List<String>... x) { @SafeVarargs S4(List<String>... x) { this.x = x; } @SafeVarargs public List<String>[] x() { return x; } }
