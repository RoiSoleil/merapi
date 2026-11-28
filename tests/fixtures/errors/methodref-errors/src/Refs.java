import java.util.*;
import java.util.function.*;

public class Refs {
    static int stat(String s) { return 0; }
    int inst(String s) { return 1; }
    static void overload(int x) {}
    static void overload(String s) {}

    void test() {
        Function<String, Integer> a = Refs::inst;
        Function<Refs, Integer> b = Refs::stat;
        Supplier<String> c = String::length;
        Function<String, String> d = String::length;
        Runnable e = Refs::nothing;
        Consumer<Object> f = Refs::overload;
        Supplier<Refs> g = Refs::new;
        BiFunction<String, String, Integer> h = Refs::new;
        IntFunction<int[]> i = int[]::new;
        Function<String, int[]> j = int[]::new;
        Object k = Refs::stat;
        Comparator<String> l = String::compareToIgnoreCase;
    }
}
