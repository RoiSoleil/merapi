package boxed;
import java.util.*;
import java.util.function.*;
public class Boxed {
    static class A<T> { T t; Integer i = 1; Long l = 2L; Short s = 3; Byte b = 4; Character c = 'c'; Double d = 1.5; Float f = 2f; Boolean z = true; static Integer si = 5; T[] a; Integer[] ia = {1, 2, 3}; List<T> li; private Integer p = 7; private T pt; private static Integer ps = 8; String str = "s"; int prim = 3; A<T> next() { return this; } }
    static class B extends A<Integer> { void m(B o) { super.i++; super.t++; this.t--; i++; t++; o.super_(); B.super.i--; } void super_() { this.i += 2; super.t += 3; ++super.t; } }
    Integer own = 1; static Integer sown = 2; static int k; static final int K = 1; Integer[] arr = {1, 2, 3}; A<Integer> fa = new A<>();
    static <N extends Integer> void bound(A<N> a) { k += a.t; }
    static void prims(A<Integer> y) { y.l += 3; Integer li = 1; li++; ++li; li += 2; k += li++; final int fz = 1; Long ll = 2L; ll--; y.s++; y.b--; ++y.c; y.d *= 2; y.f /= 2; y.z &= false; y.z ^= true; y.l >>= 1; y.l >>>= 2L; y.i <<= 1L; y.i %= 3; y.c++; long r = y.l++; k += (int) r; char c = y.c--; short s = ++y.s; k += c + s; Object o = y.i++; Number n = y.t++; k += (Integer) o + n.intValue(); }
    static void stat(A<Integer> y) { y.si++; A.si++; ++y.si; y.si += 2; y.next().si--; y.ps++; A.ps--; sown++; Boxed.sown += 2; y.ps *= 2; }
    static void priv(A<Integer> y) { y.p++; ++y.p; y.p += 2; y.pt++; y.pt -= 1; y.next().pt++; int q = y.p--; k += q; }
    static void arrays(Integer[] a, Integer[][] m, final int fi, int vi, Integer bi, byte by) { a[0]++; a[K]++; a[fi]++; a[vi]++; a[bi]++; a[by]--; a[vi++]++; a[a[0] > 0 ? 1 : 2] += 2; m[1][vi - 1]++; m[fi] [K] += 3; ++a[1 + 1]; a['\0']++; k += a[(1)]++; }
    static void finals(final A<Integer> y, final Integer[] a) { y.t++; y.i += 2; a[1]++; final A<Integer> z = y; z.t++; for (final A<Integer> w : Arrays.asList(y)) w.t++; A<Integer> eff = y; eff.t++; }
    static void lambdas(A<Integer> y, final A<Integer> fy, Integer[] a) {
        A<Integer> loc = y; int ix = 1;
        run(() -> y.t++); run(() -> { y.i++; fy.i++; loc.t += 2; a[ix]++; A<Integer> in = y; in.t++; run(() -> { in.t++; y.t++; }); });
        IntSupplier s = () -> y.t++; k += s.getAsInt(); Consumer<A<Integer>> c = x -> x.t++; c.accept(y);
        new Object() { void m() { y.t++; fy.t++; a[ix]++; run(() -> { y.t++; fy.i--; }); } }.m();
        class Loc { Integer li = 1; void m() { li++; y.i++; loc.i--; Loc o = this; o.li++; run(() -> o.li++); } } new Loc().m();
    }
    static void run(Runnable r) { r.run(); }
    void outer(Boxed o) { own++; this.own++; o.own++; Boxed.this.own--; o.fa.t++; fa.t++; this.fa.t += 1; arr[1]++; o.arr[2]--; new Object() { void m() { own++; Boxed.this.own++; fa.t++; arr[0]++; o.own++; } }.m(); run(() -> { own++; fa.t++; arr[1]++; o.own--; }); }
    static void loops(A<Integer> y) { for (y.t = 0; y.t < 3; y.t++, y.i--) k++; int j = 0; while (y.t-- > 0) j++; do { j += y.t++; } while (y.t < 2); switch (y.t++) { case 2: k++; } if (y.t++ > 1 && --y.t > 0) k++; k += y.t++ + ++y.t * y.t--; k = y.t > 0 ? y.t++ : y.t--; assert y.t++ < 100; String s = "" + y.t++ + y.i--; k += s.length(); y.str += y.t++; }
    static void nested(A<A<Integer>> y, A<Integer[]> z) { y.t.t++; (y.t).t++; ((y.t.t))--; y.next().t.t += y.t.t++; z.t[0]++; z.t[y.t.t > 0 ? 0 : 1] += 2; ((A<Integer>) (Object) y.t).t++; (k > 0 ? y.t : y.next().t).t++; new A<Integer>().i++; y.t.t = y.t.t++; y.t.prim += y.t.i++; y.t.i += (y.t.i = 3); y.t.prim += (y.t.prim = 4); y.t.prim++; }
    static void multi(A<A<Integer>> y) {
        y
            .t
            .t++;
        y.next()
            .t.t
            += 2;
        int r = y
            .t
            .i++;
        k += r
            + y.t
                .i--;
    }
    public static String run() {
        A<Integer> y = new A<>(); y.t = 3; y.pt = 4; prims(y); stat(y); priv(y); Integer[] a = {1, 2, 3, 4}; arrays(a, new Integer[][] {{1, 2}, {3, 4, 5}}, 1, 1, 1, (byte) 1); finals(y, a); lambdas(y, y, a); Boxed w = new Boxed(); w.fa.t = 1; w.outer(w); loops(y); A<A<Integer>> yy = new A<>(); yy.t = y; A<Integer[]> z = new A<>(); z.t = a; nested(yy, z); multi(yy); B b = new B(); b.t = 1; b.m(b);
        return "" + k + y.t + y.i + y.l + y.s + y.b + (int) y.c + y.d + y.f + y.z + A.si + y.p + y.pt + A.ps + y.str.length() + Arrays.toString(a) + w.own + w.fa.t + Arrays.toString(w.arr) + sown + b.t + b.i;
    }
}
