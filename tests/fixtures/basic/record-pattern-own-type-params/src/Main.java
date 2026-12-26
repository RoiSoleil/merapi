import java.util.*;

public class Main {
    static class S4 {
        interface I<T> { }
        record P<A, B>(A a, B b) implements I<A> {
            String m(I<B> i) { if (i instanceof P(var x, var y)) { B z = x; return "" + z + y; } return null; }
        }
        public static void main(String[] a) { System.out.println(new P<>(1, "q").m(new P<>("e", 4))); }
    }

    static class S5 {
        interface I<T> { }
        static String k(Object o) { return "O"; } static String k(List<?> o) { return "L"; } static String k(Number o) { return "N"; }
        record R<T>(T t) implements I<T> {
            String m(I<List<T>> i) { return i instanceof R(var x) ? k(x) : ""; }
        }
        record P<A, B extends Number>(A a, B b) implements I<A> {
            String m(I<B> i) { return i instanceof P(var x, var y) ? k(x) + k(y) : ""; }
        }
        public static void main(String[] a) { System.out.println(new R<>(1).m(new R<>(List.of())) + new P<>("", 1).m(new P<>(2, 3))); }
    }

    public static void main(String[] args) {
        S4.main(args);
        S5.main(args);
    }
}
