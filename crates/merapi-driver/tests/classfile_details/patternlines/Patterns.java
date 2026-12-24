package patternlines;
import java.util.*;
public class Patterns {
    record P(Object a, Object b) { }
    static Object id(Object o) { return o; }
    static int k;
    static boolean a(Object o) {
        return o
            instanceof String s
            && s.length() > 1;
    }
    static boolean b(Object o) {
        if (id(
                o)
            instanceof String s) { k++; }
        while (id(o)
            instanceof
                Integer i && k++ < i) { }
        boolean r =
            o
                instanceof P(
                    String x,
                    P(var y, Integer z))
            && z > 2;
        return r ||
            !(o
                instanceof P(Object q, var w));
    }
    static int c(Object o) {
        return o
            instanceof String s ? s
                .length() : o
                    instanceof Integer i
                        ? i : 0;
    }
    static int d(Object o) {
        return switch (o) {
            case P(
                String s, Integer i)
                when i
                    > 3 -> i;
            case P(
                P(var u, var v),
                String t) -> 2;
            case String s
                when s.length()
                    > 1 && id(s)
                        instanceof String q -> 3;
            default -> 0;
        };
    }
    static void e(Object o) {
        assert o
            instanceof String t : "x";
        Runnable r = () -> { if (o
            instanceof String v) k++; };
        r.run();
        do { k++; } while (o
            instanceof Integer n && n > k);
        for (int i = 0; id(i)
            instanceof Integer z && z < 2; i++) k++;
    }
    static int m(Object o) {
        switch (o) {
            case P(
                String s, Integer i):
                k += i;
                break;
            case P(
                P(var u, var v),
                String t) when t.length()
                    > 3:
                k++;
                break;
            case Integer j: { k--; break; }
            case P(Integer x,
                Integer y) : k += 2; return 5;
            default:
                k += 7;
        }
        return k;
    }
    static String n(Object o) {
        String r = switch (o) {
            case P(String s,
                Integer i) -> {
                    k += i;
                    yield s
                        + i;
                }
            case P(String s,
                P(
                  Object q,
                  Object w)) -> s
                    + q;
            case P p -> "p";
            case Object q -> "q";
        };
        return r
            + k;
    }
    static void q(Object o) {
        if (o instanceof P(var a, var b)) {
            k++;
        }
        k++;
        if (!(o
            instanceof P(String a, _x z))) return;
        k += a
            .length();
    }
    record _x(int i) { }
    static void f() { try { k++; } catch (RuntimeException e) { } }
    static void g(boolean b) { if (b) { int u; } }
    static void h() { { int z; } for (;;) { int u; if (k > 0) break; } }
    static int l() { try { return 1; } finally { int q; } }
    public static String run() { P p = new P("a", new P(1, 5)); e("s"); f(); g(true); k = 1; h(); return "" + a("ab") + b(p) + c("abc") + c(4) + d(new P("a", 5)) + d(new P(p, "s")) + d("ab") + l() + m(p) + n(p) + m(new P("a", 5)) + n(new P("a", 5)) + n(4) + k; }
}
