import java.io.*;
import java.util.function.*;

interface Pair<A, B> { String join(A a, B b); }

class Task implements Runnable {
    public void run() { System.out.println("task"); }
}

public class Main {
    static Runnable R = () -> { System.out.println("field lambda"); };

    static <T extends Object & Comparable<T>> int cmp(T t, T u) {
        Function<T, Integer> g = t::compareTo;
        return g.apply(u);
    }

    static <T extends Object & Comparable<String>> int direct(T t) {
        Function<String, Integer> g = t::compareTo;
        return g.apply("b");
    }

    static <T extends Object & Runnable, U extends T> void runAll(U u) {
        Consumer<U> c = U::run;
        c.accept(u);
    }

    public static void main(String[] args) throws Exception {
        System.out.println(cmp("a", "b"));
        System.out.println(direct("c"));
        Main.<Task, Task>runAll(new Task());
        R.run();
        Runnable twr = () -> {
            StringReader r = new StringReader("x");
            try (r) {
                System.out.println((char) r.read());
            } catch (IOException e) {
                throw new UncheckedIOException(e);
            }
        };
        twr.run();
        Pair<?, ?> p = (String a, Integer b) -> a + b;
        @SuppressWarnings("unchecked")
        Pair<String, Integer> q = (Pair<String, Integer>) p;
        System.out.println(q.join("n", 1));
    }
}
