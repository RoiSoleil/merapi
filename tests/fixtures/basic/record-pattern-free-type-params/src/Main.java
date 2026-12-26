import java.util.List;

public class Main {
    sealed interface A<T> {
    }

    record B<T>(int i) implements A<Integer> {
    }

    record C(String s) implements A<String> {
    }

    record W(A<?> a) {
    }

    sealed interface N<T, U> {
    }

    record Pair<X, Y extends X>(X x, Y y) implements N<Y, List<X>> {
    }

    record Free<X extends List<Y>, Y extends CharSequence>(X x, Y y) implements N<Integer, List<Object>> {
    }

    interface P<T> {
    }

    record Bound<X extends Comparable<X>, Y>(X x, Y y) implements P<Y> {
    }

    static int inferred(P<Number> p) {
        return p instanceof Bound(var x, var y) ? y.intValue() : 0;
    }

    static int explicit(P<Number> p) {
        return p instanceof Bound<? extends Comparable<?>, Number> b ? b.y().intValue() : 0;
    }

    static String wildcard(A<?> a) {
        return switch (a) {
            case B(int i) -> "b" + i;
            case C(var s) -> s.trim();
        };
    }

    static String captured(List<? extends A<?>> l) {
        return switch (l.get(0)) {
            case B(int i) -> "b" + i;
            case C(var s) -> s.trim();
        };
    }

    static String nested(W w) {
        return switch (w) {
            case W(B<?> b) -> "b" + b.i();
            case W(C(var s)) -> s.trim();
        };
    }

    static String known(A<String> a) {
        return switch (a) {
            case C(var s) -> s.trim();
        };
    }

    static String lower(N<? super Integer, List<Object>> n) {
        return switch (n) {
            case Pair(var x, var y) -> "pair" + x.hashCode() + y;
            case Free(var x, var y) -> "free" + x.get(0).length() + y.length();
        };
    }

    public static void main(String[] args) {
        System.out.println(wildcard(new B<String>(1)) + captured(List.of(new C(" c "))));
        System.out.println(captured(List.of(new B<Object>(2))) + nested(new W(new B<Long>(3))) + known(new C(" d ")));
        System.out.println(lower(new Free<>(List.of("abc"), "de")) + lower(new Pair<Object, Integer>(7, 8)));
        System.out.println(inferred(new Bound<>("s", 4)) + explicit(new Bound<>("s", 5)));
    }
}
