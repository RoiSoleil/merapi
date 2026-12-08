class Main {
    static void f(String fmt, Object... args) {}

    Main(Object... args) {}

    void test() {
        f("foo", null);
        f("foo", (Integer[]) null);
        f("foo", (Object[]) null);
        f("foo", null, null);
        new Main((String[]) null);
    }
}
