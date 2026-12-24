import java.util.concurrent.Callable;
import java.util.function.Function;
import java.util.function.Supplier;

class Rejected {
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

    static void m0() { l(ap(1, x0 -> of(() -> 2))); }
    static void m1() { l(ap(1, x0 -> 2)); }
    static void m2() { l(of(() -> ap(1, x0 -> 2))); }
    static void m3() { l(ap(1, x0 -> ap(1, (Integer yx0) -> 2))); }
    static void m4() { d(ap(1, x0 -> of(() -> 2L))); }
    static void m5() { d(ap(1, x0 -> 2L)); }
    static void m6() { d(of(() -> ap(1, x0 -> 2L))); }
    static void m7() { d(ap(1, x0 -> ap(1, (Integer yx0) -> 2L))); }
    static void m8() { d(ap(1, x0 -> of(() -> 2))); }
    static void m9() { d(ap(1, x0 -> 2)); }
    static void m10() { d(of(() -> ap(1, x0 -> 2))); }
    static void m11() { d(ap(1, x0 -> ap(1, (Integer yx0) -> 2))); }
    static void m12() { o3(ap(1, x1 -> of(() -> ap(1, x0 -> of(() -> 2L))))); }
    static void m13() { o3(ap(1, x1 -> ap(1, x0 -> 2L))); }
    static void m14() { o3(ap(1, x1 -> ap(1, (Integer yx1) -> ap(1, x0 -> ap(1, (Integer yx0) -> 2L))))); }
    static void m15() { l(ap(1, x1 -> of(() -> ap(1, x0 -> of(() -> 2))))); }
    static void m16() { l(ap(1, x1 -> ap(1, x0 -> 2))); }
    static void m17() { l(of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> 2))))); }
    static void m18() { l(ap(1, x1 -> ap(1, (Integer yx1) -> ap(1, x0 -> ap(1, (Integer yx0) -> 2))))); }
    static void m19() { d(ap(1, x1 -> of(() -> ap(1, x0 -> of(() -> 2L))))); }
    static void m20() { d(ap(1, x1 -> ap(1, x0 -> 2L))); }
    static void m21() { d(of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> 2L))))); }
    static void m22() { d(ap(1, x1 -> ap(1, (Integer yx1) -> ap(1, x0 -> ap(1, (Integer yx0) -> 2L))))); }
    static void m23() { d(ap(1, x1 -> of(() -> ap(1, x0 -> of(() -> 2))))); }
    static void m24() { d(ap(1, x1 -> ap(1, x0 -> 2))); }
    static void m25() { d(of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> 2))))); }
    static void m26() { d(ap(1, x1 -> ap(1, (Integer yx1) -> ap(1, x0 -> ap(1, (Integer yx0) -> 2))))); }
    static void m27() { o3(ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> of(() -> 2L))))))); }
    static void m28() { o3(ap(1, x2 -> ap(1, x1 -> ap(1, x0 -> 2L)))); }
    static void m29() { o3(ap(1, x2 -> ap(1, (Integer yx2) -> ap(1, x1 -> ap(1, (Integer yx1) -> ap(1, x0 -> ap(1, (Integer yx0) -> 2L))))))); }
    static void m30() { l(ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> of(() -> 2))))))); }
    static void m31() { l(ap(1, x2 -> ap(1, x1 -> ap(1, x0 -> 2)))); }
    static void m32() { l(of(() -> ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> 2))))))); }
    static void m33() { l(ap(1, x2 -> ap(1, (Integer yx2) -> ap(1, x1 -> ap(1, (Integer yx1) -> ap(1, x0 -> ap(1, (Integer yx0) -> 2))))))); }
    static void m34() { d(ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> of(() -> 2L))))))); }
    static void m35() { d(ap(1, x2 -> ap(1, x1 -> ap(1, x0 -> 2L)))); }
    static void m36() { d(of(() -> ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> 2L))))))); }
    static void m37() { d(ap(1, x2 -> ap(1, (Integer yx2) -> ap(1, x1 -> ap(1, (Integer yx1) -> ap(1, x0 -> ap(1, (Integer yx0) -> 2L))))))); }
    static void m38() { d(ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> of(() -> 2))))))); }
    static void m39() { d(ap(1, x2 -> ap(1, x1 -> ap(1, x0 -> 2)))); }
    static void m40() { d(of(() -> ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> 2))))))); }
    static void m41() { d(ap(1, x2 -> ap(1, (Integer yx2) -> ap(1, x1 -> ap(1, (Integer yx1) -> ap(1, x0 -> ap(1, (Integer yx0) -> 2))))))); }
    static void m42() { o3(ap(1, x3 -> of(() -> ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> of(() -> 2L))))))))); }
    static void m43() { o3(ap(1, x3 -> ap(1, x2 -> ap(1, x1 -> ap(1, x0 -> 2L))))); }
    static void m44() { o3(ap(1, x3 -> ap(1, (Integer yx3) -> ap(1, x2 -> ap(1, (Integer yx2) -> ap(1, x1 -> ap(1, (Integer yx1) -> ap(1, x0 -> ap(1, (Integer yx0) -> 2L))))))))); }
    static void m45() { l(ap(1, x3 -> of(() -> ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> of(() -> 2))))))))); }
    static void m46() { l(ap(1, x3 -> ap(1, x2 -> ap(1, x1 -> ap(1, x0 -> 2))))); }
    static void m47() { l(of(() -> ap(1, x3 -> of(() -> ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> 2))))))))); }
    static void m48() { l(ap(1, x3 -> ap(1, (Integer yx3) -> ap(1, x2 -> ap(1, (Integer yx2) -> ap(1, x1 -> ap(1, (Integer yx1) -> ap(1, x0 -> ap(1, (Integer yx0) -> 2))))))))); }
    static void m49() { d(ap(1, x3 -> of(() -> ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> of(() -> 2L))))))))); }
    static void m50() { d(ap(1, x3 -> ap(1, x2 -> ap(1, x1 -> ap(1, x0 -> 2L))))); }
    static void m51() { d(of(() -> ap(1, x3 -> of(() -> ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> 2L))))))))); }
    static void m52() { d(ap(1, x3 -> ap(1, (Integer yx3) -> ap(1, x2 -> ap(1, (Integer yx2) -> ap(1, x1 -> ap(1, (Integer yx1) -> ap(1, x0 -> ap(1, (Integer yx0) -> 2L))))))))); }
    static void m53() { d(ap(1, x3 -> of(() -> ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> of(() -> 2))))))))); }
    static void m54() { d(ap(1, x3 -> ap(1, x2 -> ap(1, x1 -> ap(1, x0 -> 2))))); }
    static void m55() { d(of(() -> ap(1, x3 -> of(() -> ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> 2))))))))); }
    static void m56() { d(ap(1, x3 -> ap(1, (Integer yx3) -> ap(1, x2 -> ap(1, (Integer yx2) -> ap(1, x1 -> ap(1, (Integer yx1) -> ap(1, x0 -> ap(1, (Integer yx0) -> 2))))))))); }
    static void m57() { Integer r = ap(1, x0 -> of(() -> 2L)); }
    static void m58() { double r = ap(1, x0 -> of(() -> 2L)); }
    static void m59() { Integer r = ap(1, x0 -> 2L); }
    static void m60() { double r = ap(1, x0 -> 2L); }
    static void m61() { Integer r = of(() -> ap(1, x0 -> 2L)); }
    static void m62() { double r = of(() -> ap(1, x0 -> 2L)); }
    static void m63() { long r = ap(1, x0 -> of(() -> 2)); }
    static void m64() { Long r = ap(1, x0 -> of(() -> 2)); }
    static void m65() { double r = ap(1, x0 -> of(() -> 2)); }
    static void m66() { long r = ap(1, x0 -> 2); }
    static void m67() { Long r = ap(1, x0 -> 2); }
    static void m68() { double r = ap(1, x0 -> 2); }
    static void m69() { long r = of(() -> ap(1, x0 -> 2)); }
    static void m70() { Long r = of(() -> ap(1, x0 -> 2)); }
    static void m71() { double r = of(() -> ap(1, x0 -> 2)); }
    static void m72() { Integer r = ap(1, x1 -> of(() -> ap(1, x0 -> of(() -> 2L)))); }
    static void m73() { double r = ap(1, x1 -> of(() -> ap(1, x0 -> of(() -> 2L)))); }
    static void m74() { Integer r = ap(1, x1 -> ap(1, x0 -> 2L)); }
    static void m75() { double r = ap(1, x1 -> ap(1, x0 -> 2L)); }
    static void m76() { Integer r = of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> 2L)))); }
    static void m77() { double r = of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> 2L)))); }
    static void m78() { long r = ap(1, x1 -> of(() -> ap(1, x0 -> of(() -> 2)))); }
    static void m79() { Long r = ap(1, x1 -> of(() -> ap(1, x0 -> of(() -> 2)))); }
    static void m80() { double r = ap(1, x1 -> of(() -> ap(1, x0 -> of(() -> 2)))); }
    static void m81() { long r = ap(1, x1 -> ap(1, x0 -> 2)); }
    static void m82() { Long r = ap(1, x1 -> ap(1, x0 -> 2)); }
    static void m83() { double r = ap(1, x1 -> ap(1, x0 -> 2)); }
    static void m84() { long r = of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> 2)))); }
    static void m85() { Long r = of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> 2)))); }
    static void m86() { double r = of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> 2)))); }
    static void m87() { Integer r = ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> of(() -> 2L)))))); }
    static void m88() { double r = ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> of(() -> 2L)))))); }
    static void m89() { Integer r = ap(1, x2 -> ap(1, x1 -> ap(1, x0 -> 2L))); }
    static void m90() { double r = ap(1, x2 -> ap(1, x1 -> ap(1, x0 -> 2L))); }
    static void m91() { Integer r = of(() -> ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> 2L)))))); }
    static void m92() { double r = of(() -> ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> 2L)))))); }
    static void m93() { long r = ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> of(() -> 2)))))); }
    static void m94() { Long r = ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> of(() -> 2)))))); }
    static void m95() { double r = ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> of(() -> 2)))))); }
    static void m96() { long r = ap(1, x2 -> ap(1, x1 -> ap(1, x0 -> 2))); }
    static void m97() { Long r = ap(1, x2 -> ap(1, x1 -> ap(1, x0 -> 2))); }
    static void m98() { double r = ap(1, x2 -> ap(1, x1 -> ap(1, x0 -> 2))); }
    static void m99() { long r = of(() -> ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> 2)))))); }
    static void m100() { Long r = of(() -> ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> 2)))))); }
    static void m101() { double r = of(() -> ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> 2)))))); }
    static void m102() { Integer r = ap(1, x3 -> of(() -> ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> of(() -> 2L)))))))); }
    static void m103() { double r = ap(1, x3 -> of(() -> ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> of(() -> 2L)))))))); }
    static void m104() { Integer r = ap(1, x3 -> ap(1, x2 -> ap(1, x1 -> ap(1, x0 -> 2L)))); }
    static void m105() { double r = ap(1, x3 -> ap(1, x2 -> ap(1, x1 -> ap(1, x0 -> 2L)))); }
    static void m106() { Integer r = of(() -> ap(1, x3 -> of(() -> ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> 2L)))))))); }
    static void m107() { double r = of(() -> ap(1, x3 -> of(() -> ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> 2L)))))))); }
    static void m108() { long r = ap(1, x3 -> of(() -> ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> of(() -> 2)))))))); }
    static void m109() { Long r = ap(1, x3 -> of(() -> ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> of(() -> 2)))))))); }
    static void m110() { double r = ap(1, x3 -> of(() -> ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> of(() -> 2)))))))); }
    static void m111() { long r = ap(1, x3 -> ap(1, x2 -> ap(1, x1 -> ap(1, x0 -> 2)))); }
    static void m112() { Long r = ap(1, x3 -> ap(1, x2 -> ap(1, x1 -> ap(1, x0 -> 2)))); }
    static void m113() { double r = ap(1, x3 -> ap(1, x2 -> ap(1, x1 -> ap(1, x0 -> 2)))); }
    static void m114() { long r = of(() -> ap(1, x3 -> of(() -> ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> 2)))))))); }
    static void m115() { Long r = of(() -> ap(1, x3 -> of(() -> ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> 2)))))))); }
    static void m116() { double r = of(() -> ap(1, x3 -> of(() -> ap(1, x2 -> of(() -> ap(1, x1 -> of(() -> ap(1, x0 -> 2)))))))); }
    static void m117() { i2(ap(1, x -> ap(1, y -> 2L))); }
    static void m118() { i3(ap(1, x -> ap(1, y -> 2f))); }
    static void m119() { i3(ap(1, x -> ap(1, y -> 2.0))); }
    static void m120() { i2(ap(1, x -> { return ap(1, y -> 2L); })); }
    static void m121() { i2(ap(1, x -> any(() -> 2L))); }
    static void m122() { i2(ap(1, x -> any(y -> 2L))); }
    static void m123() { i2(ap(1, x -> bl(true, () -> ap(1, y -> 2L)))); }
    static void m124() { i2(ap(1, x -> call(() -> ap(1, y -> 2L)))); }
    static void m125() { i2(ap(1, x -> obj)); }
    static void m126() { i2(ap(1, x -> an(1, y -> 2L))); }
    static void m127() { i2(ap(1, x -> ac(1, y -> 2L))); }
    static void m128() { i2(ap(1, x -> al(1, y -> 2L))); }
    static void m129() { i2(ap(1, x -> a2(null, y -> 2L))); }
    static void m130() { i2(ap(1, x -> id(ap(1, y -> 2L)))); }
    static void m131() { i2(ap(1, x -> (ap(1, y -> 2L)))); }
    static void m132() { i2(ap(1, x -> true ? ap(1, y -> 2L) : ap(1, z -> 2L))); }
    static void m133() { i2(ap(1, x -> true ? ap(1, y -> 2L) : 1)); }
    static void m134() { i2(ap(1, x -> switch (x) { default -> ap(1, y -> 2L); })); }
    static void m135() { i2(ap(1, x -> { if (x > 1) return ap(1, y -> 2L); return 1; })); }
    static void m136() { i2(ap(1, x -> ap(1, y -> "s"))); }
    static void m137() { i2(ap(1, x -> f0(y -> 2L))); }
    static void m138() { i2(ap(1, x -> id(id(ap(1, y -> 2L))))); }
    static void m139() { i2(an(1, y -> ap(1, z -> 2L))); }
    static void m140() { int r = ap(1, x -> ap(1, y -> 2L)); }
    static void m141() { i2(ap(1, x -> ap(1, y -> ap(1, z -> 2L)))); }
    static void m142() { i2(ap(1, x -> ap(1, y -> (byte) 1))); }
    static void m143() { i3(ap(1, x -> ap(1, y -> 1))); }
    static void m144() { sh(ap(1, x -> 1)); }
    static void m145() { sh(of(() -> ap(1, x -> 1))); }
    static void m146() { sh(of(() -> 1)); }
    static void m147() { sh(of(() -> p ? of(() -> B) : ap(1, x -> 1))); }
    static void m148() { sh(of(() -> { return switch (k) { case 0: yield of(() -> B); default: yield ap(1, x -> 1); }; })); }
    static void m149() { sh(of(() -> { return switch (k) { case 0: yield of(() -> B); default: yield ap(1, x -> I); }; })); }
    static void m150() { sh(of(() -> switch (k) { default -> ap(1, x -> 1); })); }
    static void m151() { sh(of(() -> switch (k) { default -> ap(1, x -> B); })); }
    static void m152() { sh(of(() -> p ? ap(1, x -> B) : ap(1, x -> B))); }
    static void m153() { sh(of(() -> switch (k) { case 0 -> of(() -> B); default -> ap(1, x -> s); })); }
    static void m154() { sh(of(() -> switch (k) { case 0 -> of(() -> s); default -> ap(1, x -> 1); })); }
    static void m155() { sh(of(() -> switch (k) { case 0 -> of(() -> B); default -> of(() -> s); })); }
    static void m156() { sh(of(() -> p ? of(() -> B) : of(() -> s))); }
    static void m157() { short r = of(() -> switch (k) { case 0 -> of(() -> B); default -> ap(1, x -> 1); }); }
    static void m158() { sh(p ? of(() -> B) : ap(1, x -> 1)); }
    static void m159() { sh(switch (k) { case 0 -> of(() -> B); default -> ap(1, x -> 1); }); }
    static void m160() { long r = id(ap(1, x -> b)); }
    static void m161() { double r = id(ap(1, x -> of(() -> C))); }
    static void m162() { double r = num(ap(1, x -> p ? C : B)); }
    static void m163() { float r = p ? b : id(ap(1, x -> { return I; })); }
    static void m164() { int r = id(of(() -> ap(1, x -> { if (p) return (null); return id(C); }))); }
}
