package genericlocals;
import java.util.*;
import java.util.function.*;
class Patterns<A> {
    record Pair<L, M>(L l, M m) { }
    int m(Object o) {
        class T { A v; }
        record Loc(List<String> x) { }
        interface S { } final class S1 implements S { T t; } final class S2 implements S { }

        var v = new T(); var list = List.of(v); Pair<T, List<T>> pair = new Pair<>(v, null);
        if (pair instanceof Pair<T, List<T>>(T x, List<T> y)) { T z = x; System.out.println(z); }
        int r = 0; T raw0 = v;
        Function<T, Integer> f = p -> { T w = p; return w.hashCode(); };
        for (var e : list) { T g = e; f.apply(g); }
        return r;
    }
}
