import java.util.function.*;
class FoldedOperands {
    static void p(Object o) { System.out.print(o + " "); }
    static void m(int x) { final int k = true ? 3 : x; p(k); }
    static void s(String x) { final String k = true ? "a" : x; Supplier<String> f = () -> k; p(k + f.get()); }
    static void b(boolean x) { final boolean k = true ? false : x; Supplier<Boolean> f = () -> k; p(k); p(f.get()); class L { boolean g() { return k; } } p(new L().g()); }
    static void a(boolean x) { final boolean k = true && x; final boolean j = false || x; final boolean h = false && x; p(k); p(j); p(h); BooleanSupplier f = () -> k && j && !h; p(f.getAsBoolean()); }
    public static void main(String[] a) { m(5); s("z"); b(true); a(true); a(false); }
}
