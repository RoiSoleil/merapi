import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.function.Consumer;
import java.util.function.Function;
import java.util.function.Supplier;

class Main {
    static class Box<T> {
        Box(T t, String s) {}
        <U> Box(U u, int i, T t) {}
        <U> void put(U u, String s, T t) {}
    }

    <T> Main(T t, String s) {}
    static <T> void first(T t, String s) {}
    static <T> void list(List<T> l, String s) {}
    static <T> void same(T t, List<T> l) {}
    static <T extends Number> void number(T t) {}
    static <T> void varargs(String s, T... t) {}
    static <T extends Number> void numbers(T... t) {}
    static <T, U> void map(T t, Map<T, U> m, int i) {}
    static <T> void supplier(Supplier<T> s, int i) {}
    static <T> void function(Function<String, T> f, int i) {}
    static <T> void narrow(byte b, T t) {}
    static <T> void strings(List<String> l, T t) {}
    static <T> void run(Runnable r, T t) {}
    static <T> void consumer(Consumer<String> c, T t) {}
    static <T> T id(T t) { return t; }
    static <T> List<T> one(T t) { return null; }

    void m(boolean p, List<String> ls, Box<Integer> box) {
        first(1, 2);
        list(ls, 5);
        list(5, "");
        same(1, 2);
        same(1, ls);
        number("");
        varargs(1);
        varargs(1, 2);
        numbers("");
        map(1, 2, "");
        map(1, null, "");
        supplier(() -> 1, "");
        supplier(() -> { }, 1);
        supplier(x -> 1, 1);
        function(s -> 1, "");
        narrow(300, 1);
        narrow(1L, 1);
        strings(one(1), 2);
        strings(id(ls), 2);
        strings(new ArrayList<Integer>(), 1);
        strings(new ArrayList<>(one(1)), 1);
        run(() -> { return 1; }, 1);
        run(() -> 5, 1);
        run(x -> { }, 1);
        consumer((Integer x) -> { }, 1);
        new Main(1, 2);
        new Box<>(1, 2);
        new Box<String>("", 1, 2);
        box.put(1, 2, 3);
        box.put(1, "", "");
        Main.<String>first(1, "");
    }
}
