import java.util.List;
public class Main {
    static <U> U id(U u) { return u; }
    static <T> void sink(int n, T t) {}
    static <W extends Number> void test(List<? extends W> w) { sink(id(w.get(0)), "x"); }
}
