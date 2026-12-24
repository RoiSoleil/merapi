package chainlines;
import java.util.*;
import java.util.function.*;
public class Chain {
    private int f = 1;
    private int priv() { return f; }
    private static int spriv() { return 2; }
    interface I { private int p() { return 3; } default IntSupplier q() { return this::p; } default IntSupplier r() { return () -> p() + 1; } }
    class In { private int z() { return 4; } }
    IntSupplier a() { return this::priv; }
    IntSupplier b() { return () -> f; }
    IntSupplier c(In i) { return i::z; }
    IntSupplier d() { return Chain::spriv; }
    IntSupplier e() { return (IntSupplier & java.io.Serializable) () -> f; }
    static int each(List<Integer> l) {
        int s = 0;
        for (int x : new int[] {l.size(),
                l.size() + 1,
                3}) {
            s += x;
        }
        for (int x :
            l.stream()
                .mapToInt(i -> i)
                .toArray())
            s += x;
        for (Integer x : l.toArray(
                new Integer[0])) s += x;
        return s;
    }
    static class A<T> { T t; @SuppressWarnings("unchecked") T[] g() { return (T[]) new Integer[] {5}; } }
    static Boolean bf; static int k;
    static void fluent(A<A<A<Integer>>> a, Object o) {
        k += a
            .t
            .t
            .t;
        k += (a
            .t)
            .t
            .t;
        k += (a
            .t
            .t)
            .t;
        k += ((A<Integer>)
            o)
            .t;
        k += a
            .t.t.g()
            [0];
        k += (a
            .t
            .t
            .t + 1)
            + a
                .t.t
                .t;
        int[] z = {1, a
            .t
            .t
            .t, (a
              .t
              .t.t)};
        k += z[a
            .t.t
            .t - 4] + a
            .t
            .t
            .t
            .compareTo(a
                .t
                .t.t);
    }
    static boolean chain(List<Boolean> l, Map<String, Integer> m) {
        boolean r = l.stream()
            .findFirst()
            .orElse(false);
        bf = l.stream()
            .filter(x -> x)
            .findFirst()
            .get();
        k = m
            .get("a")
            + m
                .get(
                    "b");
        k += l
            .get(0) ? m
                .get("a") : 3;
        int q = m
            .getOrDefault("z", 1)
            .hashCode();
        String s = m
            .get("a") + "x" + l
                .get(0);
        if (l
            .get(0) && !l
                .get(0)) k++;
        while (l
            .get(0) && k++ < 3) { }
        switch (m
            .get("a")) { case 1: k++; }
        Object o = (Integer) m
            .get("a");
        int cast = (int)
            m
                .get("a");
        int z = (m
            .get("a")) + (
                m.get("b"));
        z += ((m
            .get("a")));
        A<Integer> x = new A<>();
        x.t = 4;
        z += x
            .t;
        z += (
            x
            .t);
        z = x
            .t
            .intValue() + x
                .g()[0];
        long w = x
            .g()[
                0];
        z += x
            .t
            .compareTo(3) + 1;
        z = x
            .g()
            [0]
            + 2;
        A<A<Integer>> y = new A<>();
        y.t = x;
        z += y
            .t
            .t;
        z += (y
            .t)
            .t;
        y
            .t
            .t = 6;



        z = y
            .t
            .t > 3 ? y
              .t
              .t : 2;
        z += (y
            .t
            .t
            > 3 ? y
              .t
              .t : 2);
        for (int v : y
            .t
            .g()) z += v;
        for (Object v : new Object[] { y
            .t
            .t }) z++;
        boolean bb = y
            .t
            .t == 3 || y
            .t instanceof A;
        if (y
            .t
            .t == 7) z++;
        long lg = y
            .t
            .t;
        k += z + (int) w + (int) lg;
        return l
            .get(0);
    }
    public static String run() throws Exception { A<A<A<Integer>>> a = new A<>(); a.t = new A<>(); a.t.t = new A<>(); a.t.t.t = 4; fluent(a, a.t.t); Chain n = new Chain(); I i = new I() { }; return "" + n.a().getAsInt() + n.b().getAsInt() + n.c(n.new In()).getAsInt() + n.d().getAsInt() + n.e().getAsInt() + i.q().getAsInt() + i.r().getAsInt() + each(Arrays.asList(1, 2)) + chain(Arrays.asList(true), Map.of("a", 1, "b", 2)) + k; }
}
