import java.lang.ref.Cleaner;
import java.lang.ref.PhantomReference;
import java.lang.ref.ReferenceQueue;
import java.lang.ref.WeakReference;
import java.util.Map;
import java.util.Optional;
import java.util.WeakHashMap;
import java.util.function.Function;
import java.util.function.Supplier;

class R<T extends WeakReference<Integer>> extends WeakHashMap<Integer, String> {
    WeakHashMap<Integer, String> field;
    WeakHashMap<String, Integer> fine;
    Map<String, WeakHashMap<Optional<String>, String>> nested;
    WeakHashMap<Integer, String>[] array;

    R() {
    }

    WeakHashMap<Integer, String> ret() {
        return null;
    }

    <U extends WeakHashMap<Integer, U>> void generic(Object o, Integer boxed, Cleaner cleaner) {
        WeakReference<Integer> ref = new WeakReference<>(boxed);
        WeakReference<Integer> raw = new WeakReference<Integer>(Integer.valueOf(1), new ReferenceQueue<>());
        new PhantomReference<>(boxed, null);
        WeakHashMap<Object, String> map = new WeakHashMap<>();
        map.put(boxed, "x");
        map.put(o, "y");
        map.put(1, "z");
        cleaner.register(boxed, () -> {});
        Object cast = (WeakHashMap<Integer, String>) o;
        if (o instanceof WeakHashMap<?, ?> w) {
        }
        if (o instanceof WeakReference<?> w) {
        }
        Function<Integer, WeakReference<Integer>> f = WeakReference::new;
        Supplier<WeakHashMap<Integer, String>> s = WeakHashMap::new;
        var inferred = new WeakHashMap<Integer, Integer>();
        WeakHashMap<? extends Integer, String> wild = null;
        Optional<Integer> opt = Optional.empty();
        new WeakReference<>(opt);
    }

    @SuppressWarnings("identity")
    void quiet(Integer boxed) {
        WeakHashMap<Integer, String> map = new WeakHashMap<>();
        new WeakReference<>(boxed);
    }

    @SuppressWarnings("synchronization")
    void quietOld(Integer boxed) {
        new WeakReference<>(boxed);
    }

    record Rec(WeakHashMap<Integer, String> m) {
    }

    interface I extends Map<Integer, WeakHashMap<Integer, String>> {
    }
}
