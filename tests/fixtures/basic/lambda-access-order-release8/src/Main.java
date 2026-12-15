import java.util.function.Supplier;

public class Main {
    private int a = 1, b = 2, c = 3, d = 4, e = 5, f = 6;
    static class N {
        Supplier<Object> m1(Main o) { return () -> o.a; }
        Supplier<Supplier<Object>> m2(Main o) { return () -> { int k = o.b; return () -> o.c + k; }; }
        Object m3(Main o) { return o.d; }
        class Deep {
            Supplier<Object> m(Main o) { return () -> o.e; }
            Object n(Main o) { return o.f; }
        }
    }
    Supplier<Object> top() { return () -> new N().m3(this); }
    private int g = 7, h = 8;
    Supplier<Object> anon() { return () -> new Object() { public String toString() { return "" + g; } }; }
    class K { int k() { return h; } }
    int kk() { return new K().k(); }
    public static void main(String[] args) {
        Main o = new Main();
        N n = new N();
        N.Deep deep = n.new Deep();
        System.out.println(n.m1(o).get() + " " + n.m2(o).get().get() + " " + n.m3(o) + " "
            + deep.m(o).get() + " " + deep.n(o) + " " + o.top().get() + " " + o.anon().get()
            + " " + o.kk());
    }
}
