import java.util.function.Function;
import java.util.function.IntSupplier;

public class Main {
    enum C { A, B, D }

    C q;

    class Inner {
        int read(C c) {
            return switch (c) { case q.A -> 1; case Main.this.q.B -> 2; default -> 3; };
        }
    }

    static int anonymous(C c) {
        C p = null;
        return new Object() {
            int read() {
                return switch (c) { case p.A -> 1; case p.B -> 2; default -> 3; };
            }
        }.read();
    }

    static int local(C c) {
        C p = C.A;
        class L {
            int v;
            L() {
                switch (c) { case p.A: v = 1; break; case (C.B): v = 2; break; default: v = 3; }
            }
        }
        return new L().v;
    }

    static int lambda(C c, C p) {
        IntSupplier s = () -> { switch (c) { case p.A: return 1; default: return 2; } };
        return s.getAsInt();
    }

    static int nested(C c, C p) {
        IntSupplier s = () -> {
            IntSupplier t = () -> switch (c) { case p.B -> 4; default -> 5; };
            return t.getAsInt();
        };
        return s.getAsInt();
    }

    static int curried(C c) {
        Function<C, Function<C, Integer>> f = p -> z -> switch (c) { case z.A -> 1; case p.B -> 2; default -> 3; };
        return f.apply(null).apply(null);
    }

    public static void main(String[] args) {
        for (C c : C.values()) {
            System.out.println(new Main().new Inner().read(c) + " " + anonymous(c) + " " + local(c) + " " + lambda(c, null) + " " + nested(c, null) + " " + curried(c));
        }
    }
}
