import java.util.function.*;
public class X {
    private int _;
    private int a, _, b;
    int _() { return 0; }
    void m(int _) {}
    record R(int _) {}
    class _ {}
    <_> void t() {}
    void n() {
        int _ = 1;
        int c = 1, _ = 2;
        int _[] = null;
        try (AutoCloseable _ = null) {} catch (Exception _) {}
        for (int _ : new int[0]) {}
        for (int _[] : new int[0][]) {}
        IntUnaryOperator f = _ -> 1;
        BiFunction<Integer, Integer, Integer> g = (_, _) -> 1;
        IntUnaryOperator h = (int _) -> 1;
        Object o = null;
        if (o instanceof R(var _)) {}
        if (o instanceof R(int _)) {}
        if (o instanceof R(_)) {}
        if (o instanceof String _) {}
        Object p = _;
        _.toString();
        n(_);
        X._ = 1;
        java.util.List<_> l = null;
        Object q = (_) o;
        switch (o) { case R(_) -> {} default -> {} }
        switch (o) { case String _ -> {} default -> {} }
    }
}
