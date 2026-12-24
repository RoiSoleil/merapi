import java.util.*;
class Main {
    interface H<A, B extends A> { B m(A a); }
    interface K<A, B extends List<A>> { B m(A a); }
    interface L<A extends Number, B extends A> { B m(A a); }
    static <T> void v(H<? super T, ? extends T> g, T t) { }
    static <T extends Comparable<T>> void w(H<? super T, ? extends T> g, T t) { }
    static <T extends Number> void x(H<? super T, ? extends T> g, T t) { }
    static <T> void y(H<T, ? extends T> g, T t) { }
    static <T> void z(H<? super T, ?> g, T t) { }
    static <T> void k(K<? super T, ? extends List<T>> g, T t) { }
    static <T extends Integer> void u(H<? super T, ? extends T> g, T t) { }
    static <T> void i(H<? super T, ? extends Comparable<T>> g, T t) { }
    void m() {
        v((Integer x) -> x, 3);
        v((Object x) -> 3, 3);
        w((Integer x) -> x, 3);
        x((Integer x) -> x, 3);
        y((Integer x) -> x, 3);
        z((Integer x) -> x, 3);
        k((Integer x) -> null, 3);
        u((Integer x) -> x, 3);
        i((Integer x) -> x, 3);
        i((Object x) -> 3, 3);
        v((List<String> x) -> null, null);
        x((Number x) -> 3, 3);
        w((Comparable<Integer> x) -> 3, 3);
    }
}
