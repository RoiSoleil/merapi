import java.lang.ref.WeakReference;
import java.util.ArrayList;
import java.util.List;
import java.util.WeakHashMap;
import java.util.function.BiFunction;
import java.util.function.Consumer;

class S<V extends WeakReference<Long>, W extends Comparable<W> & Runnable> {
    @SuppressWarnings("identity")
    WeakHashMap<Integer, String> quietField;

    V typed;
    W intersected;

    S(WeakReference<Integer> ref, Integer... boxes) {
    }

    S(Integer boxed) {
        this(new WeakReference<>(boxed), boxed, boxed);
    }

    static <X> X id(X x) {
        return x;
    }

    void lambdas(Integer boxed, List<WeakReference<Integer>> refs) {
        Consumer<WeakHashMap<Integer, String>> c = (WeakHashMap<Integer, String> m) -> {
        };
        Consumer<WeakHashMap<Integer, String>> implicit = m -> {
        };
        BiFunction<Integer, Integer, WeakReference<Integer>> f = (a, b) -> new WeakReference<>(a);
        for (WeakReference<Integer> r : refs) {
        }
        for (var r : refs) {
        }
        S.<WeakReference<Integer>>id(null);
        Object anon = new WeakReference<Integer>(boxed) {
        };
        List<Integer> list = new ArrayList<>();
        new WeakReference<>(list.get(0));
        new WeakReference<>((Integer) boxed);
    }

    record P<T>(WeakHashMap<Integer, T> map, int x) {
        P(WeakHashMap<Integer, T> map, int x) {
            this.map = map;
            this.x = x;
        }
    }

    record Q(WeakHashMap<Short, String> map) {
        Q {
        }
    }

    enum E implements Comparable<E> {
        A;

        WeakReference<Byte> ref() {
            return null;
        }
    }

    class Inner<T> {
    }

    S<V, W>.Inner<Integer> inner;

    static class Sub extends WeakReference<Character> {
        Sub(Character c) {
            super(c);
        }
    }

    interface I<T extends WeakReference<Double>> {
        void m(WeakReference<Float> f);
    }
}
