import java.util.ArrayList;
import java.util.HashMap;
import java.util.LinkedList;
import java.util.List;
import java.util.Map;

class Pair<A, B> {
    final A a;
    final B b;

    Pair(A a, B b) {
        this.a = a;
        this.b = b;
    }

    <C> Pair<A, C> withSecond(C c) {
        return new Pair<>(a, c);
    }

    static <X, Y> Pair<X, Y> of(X x, Y y) {
        return new Pair<>(x, y);
    }

    public String toString() {
        return "(" + a + ", " + b + ")";
    }
}

class Holder<T extends Comparable<T>> {
    T best;

    void offer(T t) {
        if (best == null || t.compareTo(best) > 0) {
            best = t;
        }
    }
}

public class Main {
    static List<String> make() {
        return new ArrayList<>();
    }

    static int size(Map<String, List<Integer>> m) {
        return m.size();
    }

    static <T> List<T> twice(T t) {
        List<T> out = new LinkedList<>();
        out.add(t);
        out.add(t);
        return out;
    }

    public static void main(String[] args) {
        Pair<String, Integer> p = new Pair<>("k", 1);
        System.out.println(p);
        Pair<String, Double> q = p.withSecond(2.5);
        System.out.println(q.b + 1);
        System.out.println(Pair.of("x", 'y'));
        List<String> l = make();
        l.add("z");
        System.out.println(l);
        System.out.println(size(new HashMap<>()));
        Holder<String> h = new Holder<>();
        h.offer("b");
        h.offer("c");
        h.offer("a");
        System.out.println(h.best);
        List<Integer> t = twice(4);
        System.out.println(t);
        Map<String, Pair<Integer, Integer>> grid = new HashMap<>();
        grid.put("o", new Pair<>(0, 0));
        System.out.println(grid.get("o").a + grid.get("o").b);
        Object o = new ArrayList<>();
        System.out.println(o.getClass().getSimpleName());
    }
}
