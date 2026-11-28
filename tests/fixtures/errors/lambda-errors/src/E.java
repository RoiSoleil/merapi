import java.util.*;
import java.util.function.*;
public class E {
    static void m(Function<String, Integer> f) {}
    static <T> void g(Function<T, Integer> f, T t) {}
    static void v(Runnable r) {}
    void test() {
        m(s -> s);
        g(s -> s, "a");
        v(() -> 1);
        v(() -> { return 1; });
        Supplier<String> s = () -> { };
        Runnable r = x -> {};
        Object o = () -> {};
        Function<String, String> ff = String::lengthx;
        Supplier<Integer> si = () -> "x";
        Comparator<String> c = (a, b) -> a;
        Runnable q = () -> undefinedVar.run();
        Object p = String::length;
    }
}
