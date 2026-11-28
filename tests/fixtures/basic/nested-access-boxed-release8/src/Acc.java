public class Acc {
    private Double d = 0.1;
    private Integer n = 5;
    private int bits = 1;
    private long wide = 1;
    private String s = "a";
    private int calls;

    Acc get() {
        calls++;
        return this;
    }

    class In {
        Object run() {
            Double old = get().d++;
            Double pre = ++get().d;
            Integer m = get().n--;
            get().n *= 3;
            get().n += get().n++;
            bits <<= 3L;
            bits >>= 1L;
            wide <<= 2L;
            wide >>>= 1;
            get().s += "b";
            get().s += 1;
            Runnable r = () -> get().d++;
            r.run();
            java.util.function.Supplier<Integer> q = () -> get().n++;
            return old + " " + pre + " " + m + " " + q.get() + " " + d + " " + n + " " + bits + " " + wide + " " + s + " " + calls;
        }
    }

    static class V {
        final int k;
        V(int... a) { k = a.length; }
        V(String s, Object... a) { k = -a.length; }
    }

    static String pick(java.util.function.Function<Integer, V> f) { return "int " + f.apply(1).k; }
    static String pick(java.util.function.BiFunction<String, String, V> f) { return "str " + f.apply("a", "b").k; }

    public static void main(String[] args) {
        System.out.println(new Acc().new In().run());
        System.out.println(pick((Integer i) -> new V(i, 2, 3) { }));
        System.out.println(pick((String a, String b) -> new V(a, b) { }));
    }
}
