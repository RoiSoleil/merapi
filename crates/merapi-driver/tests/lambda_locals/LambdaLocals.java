import java.util.*;
class LambdaLocals {
    record P(Object a, Integer b) { }
    enum E { A, B }
    static int g;
    Integer boxed;
    static void run(Runnable r) { }
    void m(String[] a, List<String> l, Object o, E e, String s) {
        run(() -> { for (String x : a) System.out.println(x); });
        run(() -> { for (String x : l) System.out.println(x); });
        run(() -> { if (o instanceof P(String q, Integer c)) System.out.println(q); });
        run(() -> { synchronized (o) { g++; } });
        run(() -> { try (Scanner c = new Scanner(s)) { c.next(); } });
        run(() -> { try { g++; } finally { g--; } });
        run(() -> { int k = switch (e) { case A -> 1; case B -> { try { yield 2; } finally { g++; } } }; });
        run(() -> { run(() -> { for (String x : a) System.out.println(x); }); });
        run(() -> { new Object() { void z() { for (String x : a) System.out.println(x); } }.z(); });
        run(() -> { String u = s; u += u + g; assert u != null; });
    }
    void n(String[] a, List<String> l) {
        for (String x : a) System.out.println(x);
        for (String x : l) System.out.println(x);
    }
}
