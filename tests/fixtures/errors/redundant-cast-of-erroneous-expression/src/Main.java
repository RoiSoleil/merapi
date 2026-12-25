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
