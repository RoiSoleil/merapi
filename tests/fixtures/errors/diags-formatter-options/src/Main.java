import java.util.List;

class Main<T extends String> {
    <T extends Integer> void test(T t) {
        m(t);
    }

    void m(T t) {}

    void raw(List<? extends String> l) {
        l.add(l.get(0));
    }

    static <V> V pick(V a, V b) {
        return a;
    }

    static Object[] bounds(int a, float b) {
        return pick(a, b);
    }
}
