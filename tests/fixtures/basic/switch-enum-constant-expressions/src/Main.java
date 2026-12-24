import static java.util.concurrent.TimeUnit.*;
import java.util.concurrent.TimeUnit;
public class Main {
    enum C { A, B, D }
    static final C F = C.A;
    static int inst(C c, C p) { switch (c) { case p.B: return 1; case A: return 2; default: return 0; } }
    static int instExpr(C c, C p) { return switch (c) { case p.A -> 1; case F.B -> 2; case D -> 3; }; }
    static int instPattern(C c, C p) { return switch (c) { case p.B -> 1; case C x when x == C.D -> 4; case C x -> 5; }; }
    static int instNull(C c, C p) { return switch (c) { case null -> 9; case p.B -> 1; case (C.A) -> 2; default -> 3; }; }
    static int paren(TimeUnit t) { switch (t) { case (DAYS): return 1; case (TimeUnit.HOURS): return 2; case ((SECONDS)): return 3; default: return 0; } }
    static int parenPattern(TimeUnit t) { return switch (t) { case (DAYS) -> 1; case (TimeUnit.HOURS) -> 2; case null -> 3; case TimeUnit u -> 4; }; }
    static int object(Object o, C p) { return switch (o) { case p.B -> 1; case C.A -> 2; case DAYS -> 3; case (HOURS) -> 4; default -> 0; }; }
    interface I { int q(Object o); int r(E2 e); }
    enum E2 implements I {
        A, B { public int q(Object o) { return switch (o) { case A -> 1; case B -> 2; default -> 3; }; } };
        public int q(Object o) { return switch (o) { case A -> 4; case E2.B -> 5; default -> 6; }; }
        public int r(E2 e) { switch (e) { case A: return 7; default: return 8; } }
    }
    public static void main(String[] a) {
        for (C c : C.values()) System.out.println(inst(c, C.A) + " " + instExpr(c, C.A) + " " + instPattern(c, C.A) + " " + instNull(c, C.A) + " " + object(c, C.A));
        for (TimeUnit t : TimeUnit.values()) System.out.print(paren(t) + " " + parenPattern(t) + " " + object(t, C.A) + ",");
        System.out.println(instNull(null, C.A));
        for (E2 x : E2.values()) for (E2 y : E2.values()) System.out.print(x.q(y) + "" + x.q("") + x.r(y) + " ");
        System.out.println();
    }
}
