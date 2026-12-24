package primitive;
public class Tests {
    static int k; Integer fi = 5; int pi = 6;
    static void run(Runnable r) { r.run(); }
    static Object id(Object o) { k++; return o; }
    static int in(int i) { k++; return i; }
    static Integer bx(Integer i) { k++; return i; }
    static void a(Object o, Integer i, int j, long l) {
        run(() -> { if (o instanceof int) k++; });
        run(() -> { if (i instanceof int) k++; });
        run(() -> { if (i instanceof long) k++; });
        run(() -> { if (j instanceof byte) k++; if (j instanceof long) k++; if (l instanceof int) k++; });
        run(() -> { if (o instanceof int q) k += q; if (j instanceof byte b && b > 1) k++; });
        run(() -> { if (id(o) instanceof int && l instanceof int) k++; { boolean z = l instanceof int; } });
    }
    static boolean b(int j, long l, float f, double d, char c, byte b, short s, boolean z) {
        boolean r = j instanceof int; r |= j instanceof float; r ^= l instanceof double; r &= f instanceof float; r = d instanceof float || r; r = c instanceof byte && r; r = !(b instanceof char); r = z instanceof boolean ? s instanceof byte : j instanceof short; k += r ? 1 : 0;
        while (j instanceof byte) { j += 100; k++; }
        do { l <<= 8; } while (l instanceof int);
        for (int i = 0; i instanceof byte && i < 3; i++) k++;
        return d instanceof int;
    }
    static boolean c(Integer i, Long l, Character c, Object o, Number n, Comparable<Integer> cm) {
        k += c instanceof char ? 1 : 2; k += c instanceof int ? 1 : 2; k += n instanceof int ? 1 : 2; k += cm instanceof int ? 1 : 2; k += i instanceof double ? 1 : 2; k += i instanceof float ? 1 : 2;
        if (!(o instanceof boolean)) k++; assert o instanceof int : "x"; String s = "" + (i instanceof int); k += s.length();
        return o instanceof int;
    }
    void d() { if (in(3) instanceof int) k++; if (in(3) instanceof byte) k++; if (bx(3) instanceof int) k++; if (bx(3) instanceof long) k++; if (fi instanceof int) k++; if (pi instanceof long) k++; if (this.pi instanceof int) k++; if ((k > 0 ? 1 : 2) instanceof int) k++; if (3 instanceof int) k++; if (3 instanceof byte) k++; boolean z = in(4) instanceof long; if (id(null) instanceof int) k++; }
    static <T extends Integer> void e(T t, java.util.List<Integer> l) { if (t instanceof int) k++; }
    static void multi(Object o, int j) {
        if (o
            instanceof
                int) k++;
        boolean b = j
            instanceof byte
            && id(o)
                instanceof int;
    }
    public static String run() { a(1, 2, 3, 4L); b(1, 2, 3, 4, 'c', (byte) 1, (short) 2, true); c(1, 2L, 'c', 3, 4, 5); new Tests().d(); e(1, java.util.List.of(1)); multi(1, 2); return "" + k; }
}
