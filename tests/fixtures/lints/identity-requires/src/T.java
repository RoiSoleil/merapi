import java.lang.ref.WeakReference;
import java.util.WeakHashMap;

class T {
    @SuppressWarnings("identity")
    WeakHashMap<Integer, String> field = new WeakHashMap<>();

    @SuppressWarnings("identity")
    WeakHashMap<Integer, String> method(@SuppressWarnings("identity") WeakHashMap<Integer, String> p, Integer boxed) {
        new WeakReference<>(boxed);
        return null;
    }

    void locals(Integer boxed) {
        @SuppressWarnings("identity")
        WeakHashMap<Integer, String> local = new WeakHashMap<>();
        @SuppressWarnings("identity")
        var w = new WeakReference<>(boxed);
    }

    @SuppressWarnings("identity")
    static class C extends WeakReference<Integer> {
        C(Integer i) {
            super(i);
        }
    }

    @SuppressWarnings("identity")
    record R(WeakHashMap<Integer, String> m) {
    }

    record R2(@SuppressWarnings("identity") WeakHashMap<Integer, String> m) {
    }

    @SuppressWarnings("identity")
    <X extends WeakReference<Integer>> void tp() {
    }
}
