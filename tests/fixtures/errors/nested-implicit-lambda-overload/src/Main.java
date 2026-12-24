import java.util.function.Function;
import java.util.function.Supplier;

class Main {
    static <T> T of(Supplier<T> x) { return x.get(); }
    static <T> T id(T t) { return t; }
    static <T extends Number> T num(T t) { return t; }
    static <T> T ap(int a, Function<Integer, T> f) { return f.apply(a); }
    static String o(int x) { return "int"; }
    static String o(double x) { return "double"; }

    Object a() { return o(id(ap(1, x -> 3f))); }
    Object b() { return o(id(ap(1, (Integer x) -> 3f))); }
    Object c() { return o(num(ap(1, x -> 3f))); }
    Object d() { return o(of(() -> num(ap(1, x -> 3f)))); }
    Object f(boolean p) { return id(p ? id(o(ap(1, x -> x))) : id(ap(1, x -> x))); }
    Object e() { return o(id(ap(1, x -> 3))); }
}
