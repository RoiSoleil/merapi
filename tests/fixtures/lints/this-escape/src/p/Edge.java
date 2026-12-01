package p;

import java.io.Closeable;
import java.util.List;
import java.util.function.Consumer;

public class Edge implements Iterable<Object> {
    @SuppressWarnings("this-escape")
    private final Object quiet = leak();

    private final Object loud = leak();

    public Edge() {
        this(1);
    }

    public Edge(int x) {
        quietChain();
    }

    public Edge(Object o) {
        for (Object e : this) {
            Edge.consume(e);
        }
    }

    public Edge(String s) {
        Inner in = this.new Inner();
        in.go();
        class Local {
            void run() {
                leak();
            }
        }
        new Local().run();
    }

    public Edge(List<String> l) {
        try (Res r = new Res(this)) {
            l.forEach(x -> leak());
        } catch (Exception e) {
        }
    }

    public Edge(Consumer<Edge> c) {
        c.accept(this);
    }

    public Edge(int[] values) {
        Object[] a = { this };
        Object x = a[0];
        consume(x);
    }

    public Edge(Edge other) {
        Object o = other == null ? this : other;
        if (o instanceof Edge e) {
            e.leak();
        }
    }

    @SuppressWarnings("this-escape")
    private void quietChain() {
        leak();
    }

    public Object leak() {
        return null;
    }

    public java.util.Iterator<Object> iterator() {
        return null;
    }

    static void consume(Object o) {
    }

    class Inner {
        void go() {
            leak();
        }
    }

    static class Res implements Closeable {
        Res(Edge e) {
        }

        public void close() {
        }
    }

    public sealed static class Sealed permits Sub {
        public Sealed() {
            toString();
        }
    }

    public static final class Sub extends Sealed {
    }

    public interface I {
        default void m() {
        }

        class Impl {
            public Impl() {
                hashCode();
            }
        }
    }

    public enum E {
        A;

        E() {
            toString();
        }
    }

    public record R(int x) {
        public R {
            toString();
        }
    }

    public abstract static class Abs {
        protected Abs() {
            init();
        }

        protected abstract void init();
    }
}
