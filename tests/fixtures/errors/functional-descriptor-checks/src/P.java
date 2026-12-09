class P {
    interface FI<T extends CharSequence, V extends java.util.AbstractList<T>> {
        T m(V p);
    }
    interface G { void g(int a, int b); }
    void m(FI<? extends CharSequence, ? extends java.util.ArrayList<? extends CharSequence>> fip) { }
    void n(G g) { }
    void test() {
        m(p -> p.get(0));
        n(p -> { });
        m((java.util.ArrayList<CharSequence> p) -> p.get(0));
    }
}
