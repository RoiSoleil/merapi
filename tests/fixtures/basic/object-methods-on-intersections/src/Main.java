class Main { public static void main(String[] args) { System.out.println("ok"); }
    interface I { void m(); } interface K extends I { }
    static class X implements I, Comparable<X> { public void m() { } public int compareTo(X x) { return 0; } } static class Y implements I, Comparable<Y> { public void m() { } public int compareTo(Y x) { return 0; } }
    void a(K k, I i) { k.toString(); i.hashCode(); }
    <T extends I & Comparable<T>> void b(T t) { t.toString(); }
    <T extends I> void c(T t) { t.toString(); }
    void d(boolean b, X x, Y y) { (b ? x : y).toString(); }
    void e(java.util.List<? extends I> l) { l.get(0).toString(); }
    void f(java.util.List<? super K> l) { l.get(0).toString(); }
    <T extends I & Comparable<T>> void g(java.util.List<? extends T> t) { t.get(0).toString(); }
    void h(Object o) { ((I & Runnable) o).toString(); var v = (Runnable & I) o; v.equals(o); v.m(); v.run(); v.getClass(); }
}
