import java.util.List;
public class Main {
    static <U> U id(U u) { return u; }
    static <T> void sinkL(List<T> xs, T t) {}
    void test(List<? extends Integer> w) { sinkL(w, id("s")); }
}
