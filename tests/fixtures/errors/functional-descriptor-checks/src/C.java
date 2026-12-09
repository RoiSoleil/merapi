import java.util.function.Function;

class C {
    static class Inv<T> {
        Inv(Function<T, Integer> f) { }
        <U> Inv(U u, Function<U, T> f) { }
    }
    void m() {
        Object a = new Inv<String>(x -> x.foo());
        Object b = new Inv<String>("s", x -> x.foo());
        Object c = new Inv(x -> x.foo());
        Object d = new Inv<String>(x -> "s");
        Object e = new Inv<>((String x) -> "s");
    }
}
