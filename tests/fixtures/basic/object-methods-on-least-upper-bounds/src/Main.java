import java.util.*;
class Main { public static void main(String[] args) { System.out.println("ok"); }
    interface I { void m(); } interface K extends I { } static class X implements I, Comparable<X> { public void m() { } public int compareTo(X x) { return 0; } } static class Y implements I, Comparable<Y> { public void m() { } public int compareTo(Y x) { return 0; } }
    String a(boolean b, String s, StringBuilder t) { return (b ? s : t).toString(); }
    int b(boolean b, Integer s, String t) { var v = b ? s : t; return v.hashCode() + (v.equals(s) ? 1 : 2) + v.getClass().hashCode(); }
    <T extends I & Comparable<T>> String c(T t) { t.m(); return t.toString() + t.hashCode(); }
    <T extends Comparable<T> & I> boolean d(T t) { t.m(); return t.equals(t); }
    void e(boolean b, X x, Y y) { var z = b ? x : y; z.m(); z.toString(); List.of(x, y).get(0).toString(); List.of(x, y).get(0).m(); }
    int f(K k, CharSequence c, List<?> l) { return k.hashCode() + c.toString().length() + l.hashCode() + c.hashCode() + 1; }
    void g(Object o) { if (o instanceof I i) { i.toString(); } for (var q : Arrays.asList(1, "a")) { q.toString(); Runnable r = q::toString; } }
    interface R2 { }
}
