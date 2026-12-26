public class Main {
    static class C2 {
        sealed interface A<T, U> { }
        static class O<P> { static class X { } final class B<T> implements A<P, P> { } }
        static final class C<T> implements A<Object, T> { }
        static int n(A<? super Integer, Integer> o) { return switch (o) { case C c -> 1; }; }
        public static void main(String[] a) { System.out.println(n(new O<Integer>().new B<String>())); }
    }

    static class R1 {
        sealed interface K0<T> permits K1, K2 { }
        record K1<T, U>(K0<? super T> c0, int c1) implements K0<Number> { }
        sealed interface K2<T> extends K0<Comparable<T>> permits K3 { }
        sealed interface K3<T, U> extends K2<T> permits K4 { }
        static final class K4 implements K3<Object, String[]> { }
        static String m0(K0<?> o) { return switch (o) { case K1<?, ?>(K1<?, ?> v1, var v2) -> "0"; case K3<?, ?> v3 -> "1"; }; }
        public static void main(String[] a) { System.out.println(m0(new K1<Comparable<Object>, String>(new K4(), 1))); }
    }

    static class R3 {
        sealed interface A<T> permits B, D { }
        record B<T>(A<? super T> a) implements A<Number> { }
        sealed interface D<T> extends A<Comparable<T>> permits C { }
        static final class C implements D<Object> { }
        static int m(B<?> o) { return switch (o) { case B<?>(B<?> v) -> 0; }; }
        public static void main(String[] a) { System.out.println(m(new B<Comparable<Object>>(new C()))); }
    }

    static class R5 {
        sealed interface A<T> permits B, D { }
        record B() implements A<Number> { }
        sealed interface D<T> extends A<Comparable<T>> permits C { }
        record C() implements D<Object> { }
        record W<X>(A<? super X> a) { }
        record V<X>(A<? extends X> a) { }
        static int m(W<?> o) { return switch (o) { case W<?>(B v) -> 0; }; }
        static int n(W<?> o) { return switch (o) { case W(B v) -> 0; }; }
        static int p(V<?> o) { return switch (o) { case V(B v) -> 0; }; }
        static int q(V<? extends Number> o) { return switch (o) { case V(B v) -> 0; }; }
        static int r(W<? super Integer> o) { return switch (o) { case W(B v) -> 0; }; }
        static int s(W<? extends Number> o) { return switch (o) { case W(B v) -> 0; }; }
        static int t(V<? super Integer> o) { return switch (o) { case V(B v) -> 0; }; }
        static int u(V<? super Number> o) { return switch (o) { case V(B v) -> 0; }; }
        static <Z extends Number> int w(V<Z> o) { return switch (o) { case V(B v) -> 0; }; }
        static <Z> int x(W<Z> o) { return switch (o) { case W(B v) -> 0; }; }
    }

    public static void main(String[] args) {
        try {
            C2.main(args);
        } catch (MatchException e) {
            System.out.println("C2");
        }
        try {
            R1.main(args);
        } catch (MatchException e) {
            System.out.println("R1");
        }
        try {
            R3.main(args);
        } catch (MatchException e) {
            System.out.println("R3");
        }
    }
}
