import java.util.*;
import java.util.function.*;
class Main {
    interface P<A extends List<?>> { void m(A a); }
    interface Q<A extends List<?>> { A m(); }
    interface R<A extends Number & Comparable<?>> { void m(A a); }
    static void n(Object o) { }
    static ArrayList<String> g() { return null; }
    static void take(P<? extends Collection<String>> p) { }
    static void take2(P<? extends Collection<String>> p, int i) { }
    static void take2(P<? extends Collection<String>> p, String i) { }
    P<? extends Collection<String>> a = Main::n;
    Q<? extends Collection<String>> b = Main::g;
    Q<? extends Collection<String>> c = () -> g();
    R<? extends Integer> d = x -> {};
    R<? extends Comparable<Integer>> e = x -> {};
    void m(boolean b) {
        take(x -> {});
        take(Main::n);
        take2(x -> {}, 1);
        gen2(x -> {}, new ArrayList<String>());
        P<? extends Collection<String>> l = b ? x -> {} : Main::n;
        Object o = (P<? extends Collection<String>>) x -> {};
        P<? extends Collection<String>>[] arr = new P[] { };
    }
    P<? extends Collection<String>> r() { return x -> {}; }
    P<? extends Collection<String>> s() { return x -> { int i = ""; }; }
}
