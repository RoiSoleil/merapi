import java.util.function.Supplier;

public class Main {
    enum C { A, B }

    static int lambda(C c) {
        C p = null;
        p = C.A;
        Supplier<Integer> s = () -> switch (c) { case p.A -> 1; default -> 3; };
        return s.get();
    }

    static int anonymous(Object c) {
        C p = null;
        p = C.A;
        return new Object() { int r() { return switch (c) { case p.A -> 1; default -> 3; }; } }.r();
    }
}
