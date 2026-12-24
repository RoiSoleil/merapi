package bound;
import java.io.Serializable;
import java.util.*;
import java.util.function.*;
public class Bound {
    static <T extends Bound> In x1(T v) { return v.new In(); }
    static class G<T extends Bound> { T f; T[] fa; IntSupplier s() { return f::va; } IntSupplier s2() { return fa[0]::va; } In n() { return f.new In(); } IntSupplier s3() { return f::hash; } }
    static IntSupplier x3(List<? super S> l, Optional<S> o) { return o.get()::va; }
    int hash() { return 1; }
    int va(Object... o) { return o.length; }
    int vi(int... o) { return o.length; }
    protected int pr() { return 6; }
    Bound me() { k++; return this; }
    static int k;
    class In { private int z() { return 4; } int y() { return 5; } }
    static class S extends Bound { IntSupplier sup() { return super::pr; } IntSupplier sva() { return super::va; } IntSupplier tva() { return this::va; } }
    IntSupplier fld = this::va;
    static IntSupplier a(Bound v) { return v::va; }
    static IntSupplier b(Bound v) { return v.me()::va; }
    IntSupplier c() { return this::va; }
    static Supplier<Object> d(int[] v) { return v::clone; }
    static Supplier<int[]> d2(int[] v) { return v::clone; }
    static Supplier<Object[]> d3(Object[] v) { return v::clone; }
    static Supplier<Object> d4(String[][] v) { return v[0]::clone; }
    static Function<int[], Object> d5() { return int[]::clone; }
    static IntSupplier e(In i) { return i::z; }
    static IntSupplier f(In i) { return i::y; }
    static IntSupplier g(Bound v) { return v.new In()::z; }
    static IntSupplier h(Bound v) { return new Bound()::va; }
    static IntSupplier i(Bound v) { return (IntSupplier & Serializable) v::va; }
    static IntSupplier j(boolean p, Bound v, Bound w) { return (p ? v : w)::va; }
    static IntSupplier l(Bound v) { IntSupplier s = () -> { IntSupplier t = v.me()::va; return t.getAsInt() + k; }; return s; }
    static IntUnaryOperator m(Bound v) { return v::vi; }
    static <T extends Bound> IntSupplier n(T v) { return v::va; }
    static <T extends Bound & Comparable<String>> IntSupplier o(T v) { return v::va; }
    static void p(List<Bound> l) { for (Bound v : l) { IntSupplier s = v::va; k += s.getAsInt(); s = l.get(0)::va; k += s.getAsInt(); } }
    IntSupplier q() { return new Object() { IntSupplier r() { return Bound.this::va; } }.r(); }
    static int r(Bound v) { return s(v::va, v.me()::va); }
    static Object ser(Bound v, String a) { int z = 3; Function<String, Object> f = (Function<String, Object> & Serializable) x -> x + a + z; return (Supplier<Object> & Serializable) v.me()::toString; }
    static Supplier<Object> ser2(int[] v) { return (Supplier<Object> & Serializable) v::clone; }
    static int s(IntSupplier a, IntSupplier b) { return a.getAsInt() + b.getAsInt(); }
    public static String run() {
        Bound v = new Bound(); In i = v.new In(); p(Arrays.asList(v, v)); S s = new S();
        return "" + a(v).getAsInt() + b(v).getAsInt() + v.c().getAsInt() + e(i).getAsInt() + f(i).getAsInt() + g(v).getAsInt() + h(v).getAsInt() + i(v).getAsInt() + j(true, v, v).getAsInt() + l(v).getAsInt() + m(v).applyAsInt(3) + n(v).getAsInt() + v.q().getAsInt() + r(v) + s.sup().getAsInt() + s.sva().getAsInt() + s.tva().getAsInt() + v.fld.getAsInt()
            + ((int[]) d(new int[2]).get()).length + d2(new int[3]).get().length + d3(new String[4]).get().length + ((String[]) d4(new String[][] {{"a"}}).get()).length + ((int[]) d5().apply(new int[5])).length + k;
    }
}
