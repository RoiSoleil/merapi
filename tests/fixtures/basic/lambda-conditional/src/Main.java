import java.util.*;
import java.util.function.*;

public class Main {
    static String use(Function<Integer, String> f) { return f.apply(7); }
    static <T> T id(T t) { return t; }

    public static void main(String[] args) {
        boolean flag = args.length == 0;
        System.out.println(use(flag ? x -> "a" + x : x -> "b" + x));
        Function<Integer, String> g = id(x -> "id" + x);
        System.out.println(g.apply(1));
        Runnable r = id(() -> System.out.println("run"));
        r.run();
        Comparator<String> c = flag ? Comparator.naturalOrder() : Comparator.reverseOrder();
        System.out.println(c.compare("a", "b"));
    }
}
