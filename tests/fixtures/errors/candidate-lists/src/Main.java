import java.util.ArrayList;
import java.util.List;

class Main<X> {
    Main(X x, String... s) {}
    Main(int i) {}
    <Y> Main(Y y, X x, int i) {}
    void add(X x, List<X> l) {}
    void add(X[] x) {}
    <Y> void add(Y y, X x) {}
    static <Z> void both(Z z, int... i) {}
    static void both(int i, String s) {}
    static <T> void one(List<T> l, String s) {}
    static <T> void one(T[] t) {}
    static void format(String s, Object... o) {}
    static void format(Integer i, String s, Object... o) {}

    class Inner {
        void put(X x) {}
        void put(X x, int... i) {}
    }

    static void test(Main<String> m, Main<String>.Inner inner, List<? super Integer> l) {
        m.add(1);
        m.add(1, 2);
        m.add("", 1);
        inner.put(1);
        inner.put("", "");
        both("");
        both("", "");
        both(1, 2.0);
        one(1, 2);
        one("");
        format(true);
        format(true, 2);
        new Main<String>(true, 1);
        new Main<String>("", 1, "");
        l.add("", 1);
        new ArrayList<String>("", 1);
        Main.<String>one(1);
    }

    void self(X x) {
        add(1);
        add(x, 1);
        new Main<X>("", 1);
    }
}

class Sub extends Main<Long> {
    Sub() {
        super("", "", "");
        add(1);
        add("", "");
    }
}
