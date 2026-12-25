class Main {
    static Nope<String, Object> values;

    static void take(int[] a) {}

    @SuppressWarnings("unused")
    <T> T get(String key) {
        return (T) values.get(key);
    }

    void call(int[] a) {
        Object o = (String) nope(a);
        Object p = (Absent) nope(a);
    }
}

class Hidden {
    final int fixed = 1;

    void m() {
        Object o = (jdk.internal.misc.Unsafe) nope;
        Object p = (Object) (fixed = 2);
        Object q = (Object) (fixed++);
        Object r = (Object) nope;
    }
}
