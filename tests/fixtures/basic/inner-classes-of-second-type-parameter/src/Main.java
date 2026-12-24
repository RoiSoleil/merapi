import java.util.*;
class Main { public static void main(String[] args) { System.out.println("ok"); }
    interface Task<E> { } interface N { } static class Base<X> { }
    static class Q1<E, T extends Task<E>> { }
    static class Q2<T extends Task<T>> { }
    static class Q3<T extends Map.Entry<String, N>> { }
    static class Q4<K, V extends Map.Entry<K, K>> { V v; }
    static class Q5<E, T extends Base<E>> { }
    static class Q6<E, T extends List<Task<E>>> { }
    static class Q7<E> extends Base<Task<E>> { }
    static class Q8<E> implements Comparable<Task<E>> { public int compareTo(Task<E> o) { return 0; } }
    static class Q9<T extends Object & Task<T>> { }
    static <E, T extends Task<E>> void m() { }
    static class R1 { <E, T extends Task<E>> void m() { } }
    static class R2 { List<Task<String>> l; }
    static class R3 { <E, T extends Task<E>> void m(T t) { } }
}
