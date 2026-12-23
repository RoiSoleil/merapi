import java.util.*;
class References {
    interface Ex { void run() throws Exception; }
    static void t(Ex e) { }
    static <T extends Comparable<? super T>> T med(T... a) { return a[0]; }
    static <T> T any(T... a) { return a[0]; }
    static <T> List<T> lst(T... a) { return null; }
    static String str(int... a) { return null; }
    void m() {
        t(References::<String>med);
        t(References::med);
        t(References::any);
        t(References::<Integer>any);
        t(References::lst);
        t(References::str);
        java.util.function.Consumer<String> c = References::<String>any;
        java.util.function.Consumer<String> d = References::any;
        java.util.function.Function<String, Object> f = References::any;
        java.util.function.Function<String, Object> g = References::<CharSequence>any;
    }
    class Inner {
        void n() { t(References.this::m); }
    }
}
