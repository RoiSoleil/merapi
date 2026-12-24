import java.util.function.Supplier;

public class Main {
    enum C { A, B }

    final C q;

    Main(C c) {
        switch (c) { case q.A: q = null; break; default: q = C.A; }
    }

    static int unset(C c) {
        C p;
        switch (c) { case p.A: return 1; default: return 3; }
    }

    static int unsetObject(Object c) {
        C p;
        switch (c) { case p.A: return 1; default: return 3; }
    }

    static int fallThrough(C c) {
        C p;
        switch (c) { case C.A: p = C.B; case p.B: return 1; default: return 3; }
    }
}
