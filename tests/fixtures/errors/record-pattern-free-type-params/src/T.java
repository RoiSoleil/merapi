import java.util.List;

sealed interface A<T> {
}

record B<T>(int i) implements A<Integer> {
}

record C(String s) implements A<String> {
}

record W(A<?> a) {
}

record G<T>(A<T> a) {
}

sealed interface N<T, U> {
}

record Same<T extends Comparable<T>>(T t, List<T> l) implements N<T, T> {
}

record Pair<X, Y extends X>(X x, Y y) implements N<Y, List<X>> {
}

interface P<T> {
}

record Below<X, Y extends X>(X x, Y y) implements P<X> {
}

class T {
    int wildcard(A<?> a) {
        return switch (a) {
            case C c -> 1;
        };
    }

    void nested(W w) {
        switch (w) {
            case W(C c) -> { }
        }
    }

    int generic(G<?> g) {
        return switch (g) {
            case G(C c) -> 1;
        };
    }

    String upper(N<? extends CharSequence, ?> n) {
        return switch (n) {
            case Same(var t, var l) -> "same" + t.length() + l.get(0).length();
            case Pair(var x, var y) -> "pair" + x + y.length();
        };
    }

    boolean below(P<? extends CharSequence> p) {
        return p instanceof Below(var x, var y);
    }
}
