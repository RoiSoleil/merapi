import java.util.*;
class V<T> {
    class In<E extends Comparable<E>> { E e; }
    <T extends Runnable> void m(T a, List<? extends T> l) {
        T x = this.f;
        T y = l.get(0).run();
        List<? super T> sup = null;
        Integer z = sup.get(0);
        In<String> in = new In<>();
        Integer w = in.e;
        Map<String, ? extends List<T>> mm = null;
        String q = mm.get("").get(0);
        q(1, "x");
    }
    T f;
    static <A, B extends A> B cast(A a) { return a; }
    static <Q extends Number> void q(Q q, Q r) {}
    <T> T same(T t, V<T> v) { return v.f; }
    void raw(List l, Comparable c) { l.add(1); c.compareTo(2); }
}
