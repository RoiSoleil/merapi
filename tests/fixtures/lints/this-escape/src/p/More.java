package p;

import java.util.ArrayList;
import java.util.Iterator;
import java.util.List;
import java.util.function.Function;
import java.util.function.Supplier;

public class More {
    private final List<Object> list = new ArrayList<>();
    private final Runnable task = () -> System.out.println(this);
    private final Object anon = new Object() {
        @Override
        public String toString() {
            return More.this.describe();
        }
    };

    public More() {
        Runnable r = new Runnable() {
            public void run() {
                More.this.describe();
            }
        };
        r.run();
    }

    public More(int depth) {
        this(depth, "x");
    }

    public More(int depth, String name) {
        register(depth > 0 ? this : null);
    }

    public More(String s, Object... rest) {
        varargs(s, this);
    }

    public More(List<More> others) {
        for (More m : others) {
            m.describe();
        }
        Object[] array = new Object[] { this };
        for (Object o : array) {
            consume(o);
        }
    }

    public More(long id) {
        Object alias = this;
        Object other = alias;
        while (id > 0) {
            Object tmp = other;
            other = tmp;
            id--;
        }
        consume(other);
    }

    public More(boolean flag) {
        Object chosen = switch (flag ? 1 : 0) {
            case 0 -> "zero";
            case 1 -> {
                yield this;
            }
            default -> null;
        };
        consume(chosen);
    }

    public More(char c) {
        Function<Object, Object> f = x -> x;
        Supplier<String> s = this::describe;
        Iterator<Object> it = list.iterator();
        it.hasNext();
        consume(getClass());
        consume(new Inner().self());
    }

    public More(short s) {
        consume(new Nested(this));
        consume(new StaticNested());
        try {
            consume(s);
        } catch (RuntimeException e) {
            throw e;
        } finally {
            helper();
        }
    }

    public More(double d) {
        helper2(this);
    }

    public More(float f) {
        synchronized (this) {
            assert f > 0 : this;
        }
    }

    private void register(Object o) {
        consume(o);
    }

    private static void varargs(String s, Object... objects) {
        consume(objects);
    }

    private static void helper2(More m) {
        m.helper();
    }

    final void helper() {
        describe();
    }

    public String describe() {
        return "";
    }

    static void consume(Object o) {
    }

    class Inner {
        Object self() {
            return More.this;
        }
    }

    static class Nested {
        Nested(More m) {
            m.describe();
        }
    }

    public static class StaticNested {
        public StaticNested() {
        }
    }
}
