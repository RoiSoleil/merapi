import java.util.List;
import java.util.function.Function;
import java.util.function.Supplier;

class Main {
    static class Box<T> {}
    static <T> T first(T a, T b) { return a; }
    static <T> void array(T[] a) {}
    static <T> void suppliers(String s, Supplier<T>[] a) {}
    static <T> void list(List<? extends T> l) {}
    static <T> void box(Box<T> b) {}
    static <T> void type(Class<T> c, T t) {}
    static <T extends Number> void numbers(List<T> l) {}
    static void strings(String[] a) {}
    static <T> void same(T a, Function<T, T> f) {}
    static void capture(Function<List<? super Integer>, Object> f) {}
    static List<? super Integer> lower;

    void functional() {
        array(() -> 1);
        array(String::length);
        suppliers("", () -> 1);
        list(() -> 1);
        list(x -> x);
        list(String::length);
        strings(() -> 1);
        String[] target = () -> 1;
        same(lower, (Integer x) -> x);
        capture((Integer x) -> x);
        Function<List<String>, Object> direct = (Integer x) -> x;
    }

    void bounds(Integer i, Long l) {
        box(first(1, "s"));
        box(first(i, l));
        type(first(1, 'c'), 2);
        array(first(1, 'c'));
        numbers(first(1, 'c'));
    }
}
