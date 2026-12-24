import static q.Alerts.*;
import static q.Other.UN;
import q.*;

public class Main {
    static String expr(Code c) { return switch (c) { case FIRST -> "1"; case SECOND -> "2"; default -> "d"; }; }
    static String several(Code c) { return switch (c) { case FIRST, THIRD -> "13"; case UN -> "un"; case null -> "null"; default -> "d"; }; }
    static String mixed(Code c) { return switch (c) { case Alerts.FIRST -> "q"; case SECOND -> "s"; case (THIRD) -> "p"; case Alerts a when a.ordinal() > 5 -> "g"; case Other o -> "o"; default -> "d"; }; }
    static int stmt(Object o) { int n = 0; switch (o) { case FIRST: n += 1; case SECOND: n += 2; break; case String s: n = s.length(); break; default: n = 9; } return n; }
    static String sealed(S s) { return switch (s) { case E.A -> "A"; case E.B -> "B"; case R r -> "R"; }; }
    sealed interface S permits E, R {}
    enum E implements S { A, B; static String in(S s) { return switch (s) { case A -> "a"; case B -> "b"; case R r -> "r"; }; } }
    record R() implements S {}
    static String tv(Comparable<Other> t) { return switch (t) { case UN -> "3"; default -> "d"; }; }
    public static void main(String[] x) {
        for (Code c : new Code[] {Alerts.FIRST, Alerts.SECOND, Alerts.THIRD, Other.UN, Other.DEUX})
            System.out.println(expr(c) + several(c) + mixed(c) + stmt(c));
        System.out.println(several(null) + stmt("abcd"));
    }
}
