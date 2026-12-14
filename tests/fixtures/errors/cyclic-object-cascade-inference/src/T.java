import java.util.*;
interface I extends J {}
interface J extends I {}
class T {
    <Z> void g(Z z) {}
    <Z extends Runnable> void h(Z z) {}
    void m(Runnable r) {
        g("a");
        h(r);
        List<String> l = new ArrayList<>();
        List<String> k = List.of("a");
        List<String> e = Collections.emptyList();
    }
}
