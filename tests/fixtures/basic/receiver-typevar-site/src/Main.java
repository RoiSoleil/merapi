import java.util.List;
import java.util.function.Supplier;

public class Main extends p.Lib.A {
    static <T extends p.Lib.A> String viaVar(T t) {
        Supplier<String> s = t::m;
        return t.m() + t.f + s.get();
    }

    static <T extends p.Lib.A & Comparable<T>> String viaIntersection(List<T> l) {
        return l.isEmpty() ? "empty" : l.get(0).m();
    }

    String self() {
        return prot();
    }

    public static void main(String[] args) {
        List<? extends p.Lib.A> as = p.Lib.as();
        Supplier<String> s = () -> as.get(0).m();
        System.out.println(as.get(0).m() + as.get(0).f + s.get());
        System.out.println(viaVar(new p.Lib.A()) + p.Lib.pick(new p.Lib.A()).m());
        System.out.println("x" + p.Lib.box().value.m() + new Main().self());
    }
}
