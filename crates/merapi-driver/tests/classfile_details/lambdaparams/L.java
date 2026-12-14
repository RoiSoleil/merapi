package lambdaparams;
import java.util.*;
import java.util.function.*;
class L {
    static <K> void inc(Map<K, Integer> m, K b) {
        m.computeIfAbsent(b, k -> 1);
        Function<List<String>, Integer> f = l -> { List<String> c = l; return c.size(); };
        BiFunction<K, List<K>, K> g = (K x, List<K> y) -> x;
        String s = "";
        Supplier<List<K>> h = () -> { List<K> z = new ArrayList<>(); s.length(); return z; };
    }
    <T> void cap(T t, List<T> lt) {
        Runnable r = () -> { T u = t; lt.size(); };
    }
}
