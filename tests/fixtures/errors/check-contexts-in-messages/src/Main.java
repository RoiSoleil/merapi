import java.util.*;
import java.util.function.*;
class Main {
    interface Greeter { void a(); void b(); }
    interface One { String go(int x); }
    static Function<String, Greeter> of() { return n -> () -> n; }
    static Function<String, Greeter> of2() { return n -> { return () -> n; }; }
    static Function<String, String> of3() { return n -> () -> n; }
    static Function<String, Greeter> of4() { return n -> Object::new; }
    static Function<String, One> of5() { return n -> () -> n; }
    static Function<String, One> of6() { return n -> (String s) -> n; }
    static Function<String, One> of7() { return n -> true ? () -> n : null; }
    static Greeter g(boolean b) { return b ? () -> {} : null; }
    static Function<String, Integer> h(boolean b) { return b ? x -> x.length() : x -> -"s"; }
    Supplier<Function<String, Integer>> s = () -> true ? x -> x.length() : x -> -"s";
    static <T> T id(T t) { return t; }
    static void v(boolean b, boolean[] a) { Supplier<int[]> sa = () -> id(a); Supplier<int[]> sb = () -> b ? id(a) : null; int[] c = b ? id(a) : null; Supplier<One> d = () -> switch (1) { default -> () -> ""; }; }

    Function<String, Integer> ua = x -> -"s";
    int ub = -"s";
    Function<String, Integer> uc = x -> !"s";
    Function<String, Integer> ud = x -> -x;
    Function<String, Integer> ue = x -> { return -"s"; };
    int uf(boolean q) { return q ? -"s" : 1; }
    Function<String, Integer> ug = x -> "a" - 1;
    Function<String, Integer> uh = x -> -true;
}
