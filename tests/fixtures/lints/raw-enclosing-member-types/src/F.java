import java.util.function.*;

class F {
    interface NumFn<N extends Number> { N f(N t); }
    <X extends Number> void run(NumFn<? extends X> f) { }
    <X extends Integer> void run2(NumFn<X> f) { }
    <X> void run3(Function<? super X, ? extends X> f) { }

    void m() {
        run((Integer i) -> i);
        run(i -> i);
        run2((Integer i) -> i);
        run2(i -> i);
        run3((String s) -> s);
    }
}
