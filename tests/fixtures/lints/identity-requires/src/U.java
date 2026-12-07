import java.lang.ref.WeakReference;
import java.util.WeakHashMap;
import java.util.function.Consumer;

class U {
    record Box(WeakReference<Integer> ref, Object o) {
    }

    static class Res extends WeakReference<Integer> implements AutoCloseable {
        Res(Integer i) {
            super(i);
        }

        public void close() {
        }
    }

    void patterns(Object o, Integer boxed) throws Exception {
        if (o instanceof Box(var r, var x)) {
        }
        if (o instanceof Box(WeakReference<Integer> r, Object x)) {
        }
        switch (o) {
            case WeakReference<?> w -> {
            }
            default -> {
            }
        }
        final var fin = new WeakHashMap<Integer, Integer>();
        Consumer<WeakHashMap<Integer, String>> c = (var m) -> {
        };
        Consumer<WeakHashMap<Integer, String>> d = (final var m) -> {
        };
        try (Res res = new Res(boxed)) {
        }
        WeakHashMap<Integer, String> a, b[];
        new WeakHashMap<Integer, String>().put(boxed, null);
    }
}
