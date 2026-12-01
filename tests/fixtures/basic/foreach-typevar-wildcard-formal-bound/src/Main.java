import java.util.ArrayList;
import java.util.Iterator;
import java.util.List;

public class Main {
    interface Counter {
        String name();
    }

    static class Group<T extends Counter> implements Iterable<T> {
        final List<T> counters = new ArrayList<>();

        public Iterator<T> iterator() {
            return counters.iterator();
        }
    }

    static class SubGroup<T extends Counter> extends Group<T> {}

    static <G extends Group<?>> String names(G group) {
        StringBuilder sb = new StringBuilder();
        for (Counter c : group) {
            sb.append(c.name());
        }
        return sb.toString();
    }

    static <G extends SubGroup<? super Counter>> String superNames(G group) {
        StringBuilder sb = new StringBuilder();
        for (Counter c : group) {
            sb.append(c.name());
        }
        return sb.toString();
    }

    static <G extends Group<?>> String varNames(G group) {
        StringBuilder sb = new StringBuilder();
        for (var c : group) {
            Counter d = c;
            sb.append(d.name());
        }
        return sb.toString();
    }

    public static void main(String[] args) {
        SubGroup<Counter> g = new SubGroup<>();
        g.counters.add(() -> "a");
        g.counters.add(() -> "b");
        System.out.println(names(g));
        System.out.println(superNames(g));
        System.out.println(varNames(g));
    }
}
