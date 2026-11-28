import java.util.*;
import java.util.function.*;

public class Main {
    String name = "main";

    static int twice(int x) { return x * 2; }
    String greet(String s) { return name + ":" + s; }
    static String join(String... parts) { return String.join("-", parts); }

    void inst() {
        Function<String, String> g = this::greet;
        System.out.println(g.apply("hey"));
        Supplier<String> ts = super::toString;
        System.out.println(ts.get().startsWith("Main@"));
    }

    public static void main(String[] args) {
        Function<String, Integer> len = String::length;
        System.out.println(len.apply("hello"));
        IntUnaryOperator tw = Main::twice;
        System.out.println(tw.applyAsInt(21));
        Supplier<Object> so = Object::new;
        System.out.println(so.get().getClass().getName());
        Function<Integer, int[]> arr = int[]::new;
        System.out.println(arr.apply(4).length);
        IntFunction<String[]> sarr = String[]::new;
        System.out.println(sarr.apply(2).length);
        String hello = "hello";
        Supplier<String> up = hello::toUpperCase;
        System.out.println(up.get());
        Consumer<String> pr = System.out::println;
        pr.accept("printed");
        BiFunction<String, String, Boolean> eq = String::equals;
        System.out.println(eq.apply("a", "a"));
        Supplier<List<String>> mk = ArrayList::new;
        List<String> l = mk.get();
        l.add("x");
        System.out.println(l);
        Function<String, Integer> parse = Integer::parseInt;
        System.out.println(parse.apply("42") + 1);
        BiFunction<String, String, String> j2 = Main::join;
        System.out.println(j2.apply("a", "b"));
        StringBuilder sb = new StringBuilder("abc");
        IntSupplier sbl = sb::length;
        System.out.println(sbl.getAsInt());
        new Main().inst();
        Comparator<String> cmp = String::compareTo;
        System.out.println(cmp.compare("a", "b"));
        Function<String, StringBuilder> sbn = StringBuilder::new;
        System.out.println(sbn.apply("q").append("!"));
    }
}
