import java.util.concurrent.Callable;
import java.util.function.Function;
import java.util.function.Supplier;

class Accepted {
    static <T> T of(Supplier<T> x) { return null; }
    static <T> T ap(int a, Function<Integer, T> f) { return null; }
    static <T> T bl(boolean b, Supplier<? extends T> x) { return null; }
    static <T extends Comparable<T>> T cmp(Supplier<T> x) { return null; }
    static <T> T call(Callable<T> c) { return null; }
    static void d(double x) { }
    static void l(long x) { }
    static void f(float x) { }
    static void s(short x) { }
    static void o3(int x) { }
    static void o3(long x) { }
    static void o3(double x) { }
    static void o4(long x) { }
    static void o4(Integer x) { }
    static void i2(int x) { }
    static void i2(long x) { }
    static void i3(long x) { }
    static void i3(double x) { }
    static void i4(Integer x) { }
    static void i4(Long x) { }
    static void i5(int x) { }
    static void i5(Object x) { }
    static void i6(int x) { }
    static void i6(String x) { }
    static void i7(int x) { }
    static void i7(Long x) { }
    static <T> T any(Function<Integer, T> f) { return null; }
    static <T extends Number> T an(int a, Function<Integer, T> f) { return null; }
    static <T extends Comparable<T>> T ac(int a, Function<Integer, T> f) { return null; }
    static <T> java.util.List<T> al(int a, Function<Integer, T> f) { return null; }
    static <T> T a2(T t, Function<Integer, T> f) { return null; }
    static <T> T any() { return null; }
    static <T> T id(T t) { return t; }
    static <T> T f0(Function<T, T> f) { return null; }
    static Object obj;
    static <T, V extends T> T two(T t, Supplier<V> v) { return t; }
    static <T extends Number> T num(T t) { return t; }
    static <T> void o7(T x) { }
    static void o7(double x) { }
    static void sh(short x) { }
    static void ch(char x) { }
    static void cc(Character x) { }
    static void ob(Object x) { }
    static int k; static boolean p; static Byte B; static byte b; static Character C; static Integer I; static short s; static float f;

    static void m0() { o3(ap(1, x0 -> of(() -> 2L))); }
    static void m1() { o3(ap(1, x0 -> 2L)); }
    static void m2() { o3(of(() -> ap(1, x0 -> 2L))); }
    static void m3() { o3(ap(1, x0 -> ap(1, (Integer yx0) -> 2L))); }
    static void m4() { o3(ap(1, x0 -> of(() -> 2))); }
    static void m5() { o3(ap(1, x0 -> 2)); }
    static void m6() { o3(of(() -> ap(1, x0 -> 2))); }
    static void m7() { o3(ap(1, x0 -> ap(1, (Integer yx0) -> 2))); }
    static void m8() { l(ap(1, x0 -> of(() -> 2L))); }
    static void m9() { l(ap(1, x0 -> 2L)); }
    static void m10() { l(of(() -> ap(1, x0 -> 2L))); }
    static void m11() { l(ap(1, x0 -> ap(1, (Integer yx0) -> 2L))); }
    static void m12() { o4(ap(1, x0 -> of(() -> 2L))); }
    static void m13() { o4(ap(1, x0 -> 2L)); }
    static void m14() { o4(of(() -> ap(1, x0 -> 2L))); }
    static void m15() { o4(ap(1, x0 -> ap(1, (Integer yx0) -> 2L))); }
    static void m16() { o4(ap(1, x0 -> of(() -> 2))); }
    static void m17() { o4(ap(1, x0 -> 2)); }
    static void m18() { o4(of(() -> ap(1, x0 -> 2))); }
    static void m19() { o4(ap(1, x0 -> ap(1, (Integer yx0) -> 2))); }
    static void m20() { o3(of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> 2L))))); }
    static void m21() { o3(ap(1, x1 -> of(() -> ap(1, x0 -> of(() -> 2))))); }
    static void m22() { o3(ap(1, x1 -> ap(1, x0 -> 2))); }
    static void m23() { o3(of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> 2))))); }
    static void m24() { o3(ap(1, x1 -> ap(1, (Integer yx1) -> ap(1, x0 -> ap(1, (Integer yx0) -> 2))))); }
    static void m25() { l(ap(1, x1 -> of(() -> ap(1, x0 -> of(() -> 2L))))); }
    static void m26() { l(ap(1, x1 -> ap(1, x0 -> 2L))); }
    static void m27() { l(of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> 2L))))); }
    static void m28() { l(ap(1, x1 -> ap(1, (Integer yx1) -> ap(1, x0 -> ap(1, (Integer yx0) -> 2L))))); }
    static void m29() { o4(ap(1, x1 -> of(() -> ap(1, x0 -> of(() -> 2L))))); }
    static void m30() { o4(ap(1, x1 -> ap(1, x0 -> 2L))); }
    static void m31() { o4(of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> 2L))))); }
    static void m32() { o4(ap(1, x1 -> ap(1, (Integer yx1) -> ap(1, x0 -> ap(1, (Integer yx0) -> 2L))))); }
    static void m33() { o4(ap(1, x1 -> of(() -> ap(1, x0 -> of(() -> 2))))); }
    static void m34() { o4(ap(1, x1 -> ap(1, x0 -> 2))); }
    static void m35() { o4(of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> 2))))); }
    static void m36() { o4(ap(1, x1 -> ap(1, (Integer yx1) -> ap(1, x0 -> ap(1, (Integer yx0) -> 2))))); }
    static void m37() { o3(of(() -> ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> 2L))))))); }
    static void m38() { o3(ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> of(() -> 2))))))); }
    static void m39() { o3(ap(1, x2 -> ap(1, x1 -> ap(1, x0 -> 2)))); }
    static void m40() { o3(of(() -> ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> 2))))))); }
    static void m41() { o3(ap(1, x2 -> ap(1, (Integer yx2) -> ap(1, x1 -> ap(1, (Integer yx1) -> ap(1, x0 -> ap(1, (Integer yx0) -> 2))))))); }
    static void m42() { l(ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> of(() -> 2L))))))); }
    static void m43() { l(ap(1, x2 -> ap(1, x1 -> ap(1, x0 -> 2L)))); }
    static void m44() { l(of(() -> ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> 2L))))))); }
    static void m45() { l(ap(1, x2 -> ap(1, (Integer yx2) -> ap(1, x1 -> ap(1, (Integer yx1) -> ap(1, x0 -> ap(1, (Integer yx0) -> 2L))))))); }
    static void m46() { o4(ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> of(() -> 2L))))))); }
    static void m47() { o4(ap(1, x2 -> ap(1, x1 -> ap(1, x0 -> 2L)))); }
    static void m48() { o4(of(() -> ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> 2L))))))); }
    static void m49() { o4(ap(1, x2 -> ap(1, (Integer yx2) -> ap(1, x1 -> ap(1, (Integer yx1) -> ap(1, x0 -> ap(1, (Integer yx0) -> 2L))))))); }
    static void m50() { o4(ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> of(() -> 2))))))); }
    static void m51() { o4(ap(1, x2 -> ap(1, x1 -> ap(1, x0 -> 2)))); }
    static void m52() { o4(of(() -> ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> 2))))))); }
    static void m53() { o4(ap(1, x2 -> ap(1, (Integer yx2) -> ap(1, x1 -> ap(1, (Integer yx1) -> ap(1, x0 -> ap(1, (Integer yx0) -> 2))))))); }
    static void m54() { o3(of(() -> ap(1, x3 -> of(() -> ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> 2L))))))))); }
    static void m55() { o3(ap(1, x3 -> of(() -> ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> of(() -> 2))))))))); }
    static void m56() { o3(ap(1, x3 -> ap(1, x2 -> ap(1, x1 -> ap(1, x0 -> 2))))); }
    static void m57() { o3(of(() -> ap(1, x3 -> of(() -> ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> 2))))))))); }
    static void m58() { o3(ap(1, x3 -> ap(1, (Integer yx3) -> ap(1, x2 -> ap(1, (Integer yx2) -> ap(1, x1 -> ap(1, (Integer yx1) -> ap(1, x0 -> ap(1, (Integer yx0) -> 2))))))))); }
    static void m59() { l(ap(1, x3 -> of(() -> ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> of(() -> 2L))))))))); }
    static void m60() { l(ap(1, x3 -> ap(1, x2 -> ap(1, x1 -> ap(1, x0 -> 2L))))); }
    static void m61() { l(of(() -> ap(1, x3 -> of(() -> ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> 2L))))))))); }
    static void m62() { l(ap(1, x3 -> ap(1, (Integer yx3) -> ap(1, x2 -> ap(1, (Integer yx2) -> ap(1, x1 -> ap(1, (Integer yx1) -> ap(1, x0 -> ap(1, (Integer yx0) -> 2L))))))))); }
    static void m63() { o4(ap(1, x3 -> of(() -> ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> of(() -> 2L))))))))); }
    static void m64() { o4(ap(1, x3 -> ap(1, x2 -> ap(1, x1 -> ap(1, x0 -> 2L))))); }
    static void m65() { o4(of(() -> ap(1, x3 -> of(() -> ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> 2L))))))))); }
    static void m66() { o4(ap(1, x3 -> ap(1, (Integer yx3) -> ap(1, x2 -> ap(1, (Integer yx2) -> ap(1, x1 -> ap(1, (Integer yx1) -> ap(1, x0 -> ap(1, (Integer yx0) -> 2L))))))))); }
    static void m67() { o4(ap(1, x3 -> of(() -> ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> of(() -> 2))))))))); }
    static void m68() { o4(ap(1, x3 -> ap(1, x2 -> ap(1, x1 -> ap(1, x0 -> 2))))); }
    static void m69() { o4(of(() -> ap(1, x3 -> of(() -> ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> 2))))))))); }
    static void m70() { o4(ap(1, x3 -> ap(1, (Integer yx3) -> ap(1, x2 -> ap(1, (Integer yx2) -> ap(1, x1 -> ap(1, (Integer yx1) -> ap(1, x0 -> ap(1, (Integer yx0) -> 2))))))))); }
    static void m71() { long r = ap(1, x0 -> of(() -> 2L)); }
    static void m72() { Long r = ap(1, x0 -> of(() -> 2L)); }
    static void m73() { Object r = ap(1, x0 -> of(() -> 2L)); }
    static void m74() { long r = ap(1, x0 -> 2L); }
    static void m75() { Long r = ap(1, x0 -> 2L); }
    static void m76() { Object r = ap(1, x0 -> 2L); }
    static void m77() { long r = of(() -> ap(1, x0 -> 2L)); }
    static void m78() { Long r = of(() -> ap(1, x0 -> 2L)); }
    static void m79() { Object r = of(() -> ap(1, x0 -> 2L)); }
    static void m80() { Object r = ap(1, x0 -> of(() -> 2)); }
    static void m81() { Integer r = ap(1, x0 -> of(() -> 2)); }
    static void m82() { Object r = ap(1, x0 -> 2); }
    static void m83() { Integer r = ap(1, x0 -> 2); }
    static void m84() { Object r = of(() -> ap(1, x0 -> 2)); }
    static void m85() { Integer r = of(() -> ap(1, x0 -> 2)); }
    static void m86() { long r = ap(1, x1 -> of(() -> ap(1, x0 -> of(() -> 2L)))); }
    static void m87() { Long r = ap(1, x1 -> of(() -> ap(1, x0 -> of(() -> 2L)))); }
    static void m88() { Object r = ap(1, x1 -> of(() -> ap(1, x0 -> of(() -> 2L)))); }
    static void m89() { long r = ap(1, x1 -> ap(1, x0 -> 2L)); }
    static void m90() { Long r = ap(1, x1 -> ap(1, x0 -> 2L)); }
    static void m91() { Object r = ap(1, x1 -> ap(1, x0 -> 2L)); }
    static void m92() { long r = of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> 2L)))); }
    static void m93() { Long r = of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> 2L)))); }
    static void m94() { Object r = of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> 2L)))); }
    static void m95() { Object r = ap(1, x1 -> of(() -> ap(1, x0 -> of(() -> 2)))); }
    static void m96() { Integer r = ap(1, x1 -> of(() -> ap(1, x0 -> of(() -> 2)))); }
    static void m97() { Object r = ap(1, x1 -> ap(1, x0 -> 2)); }
    static void m98() { Integer r = ap(1, x1 -> ap(1, x0 -> 2)); }
    static void m99() { Object r = of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> 2)))); }
    static void m100() { Integer r = of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> 2)))); }
    static void m101() { long r = ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> of(() -> 2L)))))); }
    static void m102() { Long r = ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> of(() -> 2L)))))); }
    static void m103() { Object r = ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> of(() -> 2L)))))); }
    static void m104() { long r = ap(1, x2 -> ap(1, x1 -> ap(1, x0 -> 2L))); }
    static void m105() { Long r = ap(1, x2 -> ap(1, x1 -> ap(1, x0 -> 2L))); }
    static void m106() { Object r = ap(1, x2 -> ap(1, x1 -> ap(1, x0 -> 2L))); }
    static void m107() { long r = of(() -> ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> 2L)))))); }
    static void m108() { Long r = of(() -> ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> 2L)))))); }
    static void m109() { Object r = of(() -> ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> 2L)))))); }
    static void m110() { Object r = ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> of(() -> 2)))))); }
    static void m111() { Integer r = ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> of(() -> 2)))))); }
    static void m112() { Object r = ap(1, x2 -> ap(1, x1 -> ap(1, x0 -> 2))); }
    static void m113() { Integer r = ap(1, x2 -> ap(1, x1 -> ap(1, x0 -> 2))); }
    static void m114() { Object r = of(() -> ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> 2)))))); }
    static void m115() { Integer r = of(() -> ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> 2)))))); }
    static void m116() { long r = ap(1, x3 -> of(() -> ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> of(() -> 2L)))))))); }
    static void m117() { Long r = ap(1, x3 -> of(() -> ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> of(() -> 2L)))))))); }
    static void m118() { Object r = ap(1, x3 -> of(() -> ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> of(() -> 2L)))))))); }
    static void m119() { long r = ap(1, x3 -> ap(1, x2 -> ap(1, x1 -> ap(1, x0 -> 2L)))); }
    static void m120() { Long r = ap(1, x3 -> ap(1, x2 -> ap(1, x1 -> ap(1, x0 -> 2L)))); }
    static void m121() { Object r = ap(1, x3 -> ap(1, x2 -> ap(1, x1 -> ap(1, x0 -> 2L)))); }
    static void m122() { long r = of(() -> ap(1, x3 -> of(() -> ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> 2L)))))))); }
    static void m123() { Long r = of(() -> ap(1, x3 -> of(() -> ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> 2L)))))))); }
    static void m124() { Object r = of(() -> ap(1, x3 -> of(() -> ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> 2L)))))))); }
    static void m125() { Object r = ap(1, x3 -> of(() -> ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> of(() -> 2)))))))); }
    static void m126() { Integer r = ap(1, x3 -> of(() -> ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> of(() -> 2)))))))); }
    static void m127() { Object r = ap(1, x3 -> ap(1, x2 -> ap(1, x1 -> ap(1, x0 -> 2)))); }
    static void m128() { Integer r = ap(1, x3 -> ap(1, x2 -> ap(1, x1 -> ap(1, x0 -> 2)))); }
    static void m129() { Object r = of(() -> ap(1, x3 -> of(() -> ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> 2)))))))); }
    static void m130() { Integer r = of(() -> ap(1, x3 -> of(() -> ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> 2)))))))); }
    static void m131() { i4(ap(1, x -> ap(1, y -> 2L))); }
    static void m132() { i5(ap(1, x -> ap(1, y -> 2L))); }
    static void m133() { i6(ap(1, x -> ap(1, y -> "s"))); }
    static void m134() { i7(ap(1, x -> ap(1, y -> 2L))); }
    static void m135() { o4(ap(1, x -> ap(1, y -> 2L))); }
    static void m136() { o4(ap(1, x -> ap(1, y -> 2))); }
    static void m137() { i2(ap(1, x -> ap(1, (Integer y) -> 2L))); }
    static void m138() { i2(ap(1, (Integer x) -> ap(1, y -> 2L))); }
    static void m139() { i2(ap(1, x -> of(() -> 2L))); }
    static void m140() { i2(of(() -> ap(1, x -> ap(1, y -> 2L)))); }
    static void m141() { i2(ap(1, x -> true ? ap(1, y -> 2L) : 2L)); }
    static void m142() { i2(ap(1, x -> ap(1, y -> y))); }
    static void m143() { i2(ap(1, x -> a2(2L, y -> 2L))); }
    static void m144() { i2(ap(1, x -> { if (x > 1) return ap(1, y -> 2L); return 2L; })); }
    static void m145() { i2(of(() -> ap(1, y -> ap(1, z -> 2L)))); }
    static void m146() { i2(ap(1, (Integer x) -> ap(1, y -> ap(1, z -> 2L)))); }
    static void m147() { i2(id(ap(1, y -> ap(1, z -> 2L)))); }
    static void m148() { i2(ap(1, y -> ap(1, z -> 2))); }
    static void m149() { i2(cmp(() -> ap(1, y -> ap(1, z -> 2L)))); }
    static void m150() { i2(ap(1, y -> Long.valueOf(ap(1, z -> 2L)))); }
    static void m151() { i5(ap(1, x -> ap(1, y -> "s"))); }
    static void m152() { long r = ap(1, x -> ap(1, y -> 2L)); }
    static void m153() { i2(ap(1, Integer::longValue)); }
    static void m154() { i2(ap(1, x -> ap(1, Integer::longValue))); }
    static void m155() { i2(1 > 0 ? ap(1, x -> ap(1, y -> 2L)) : 1L); }
    static void m156() { i2(ap(1, x -> bl(true, () -> 2L))); }
    static void m157() { i2(ap(1, x -> two(2L, () -> 2L))); }
    static void m158() { long r = id(id(ap(1, x -> 2L))); }
}
