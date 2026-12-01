import java.util.ArrayList;
import java.util.Iterator;
import java.util.List;

public class Main {
    interface Counter {
        String name();
    }

    interface Box<T extends Counter> extends Iterable<T> {}

    static class Group implements Box<Counter>, Runnable {
        final List<Counter> counters = new ArrayList<>();

        public Iterator<Counter> iterator() {
            return counters.iterator();
        }

        public void run() {}
    }

    static <X extends Box<?> & Runnable> String first(X x) {
        StringBuilder sb = new StringBuilder();
        for (Counter c : x) {
            sb.append(c.name());
        }
        x.run();
        return sb.toString();
    }

    static <X extends Runnable & Box<? super Counter>> String second(X x) {
        StringBuilder sb = new StringBuilder();
        for (Counter c : x) {
            sb.append(c.name());
        }
        return sb.toString();
    }

    public static void main(String[] args) {
        Group g = new Group();
        g.counters.add(() -> "a");
        g.counters.add(() -> "b");
        System.out.println(first(g));
        System.out.println(second(g));
    }
}
