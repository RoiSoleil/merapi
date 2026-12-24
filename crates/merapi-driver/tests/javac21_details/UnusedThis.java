@interface UnusedThisValue { int value() default 0; }
class UnusedThis {
    final int X = 41;
    static final int S = 2;
    Runnable m0(int p) { final int Y = 1; return () -> { @UnusedThisValue(X) record R(int q) { } }; }
    Runnable m1(int p) { final int Y = 1; return () -> { @UnusedThisValue(value = X) record R(int q) { } }; }
    Runnable m2(int p) { final int Y = 1; return () -> { @UnusedThisValue(S) record R(int q) { } }; }
    Runnable m3(int p) { final int Y = 1; return () -> { @UnusedThisValue(Y) record R(int q) { } }; }
    Runnable m4(int p) { final int Y = 1; return () -> { @UnusedThisValue(UnusedThis.S) record R(int q) { } }; }
    Runnable m5(int p) { final int Y = 1; return () -> { @UnusedThisValue(X) interface I { } }; }
    Runnable m6(int p) { final int Y = 1; return () -> { @UnusedThisValue(X) enum E { } }; }
    Runnable m7(int p) { final int Y = 1; return () -> { @UnusedThisValue(X) int k = 0; }; }
    Runnable m8(int p) { final int Y = 1; return () -> { int k = X; }; }
    Runnable m9(int p) { final int Y = 1; return () -> { int k = X + 1; }; }
    Runnable m10(int p) { final int Y = 1; return () -> { int k = this.X; }; }
    Runnable m11(int p) { final int Y = 1; return () -> { int k = S; }; }
    Runnable m12(int p) { final int Y = 1; return () -> { for (@UnusedThisValue(X) int i = 0; i < 1; i++) { } }; }
    Runnable m13(int p) { final int Y = 1; return () -> { @UnusedThisValue(X) record R(int q) { } new R(1); }; }
    Runnable m14(int p) { final int Y = 1; return () -> { Runnable r = () -> { @UnusedThisValue(X) record R(int q) { } }; }; }
    Runnable m15(int p) { final int Y = 1; return () -> { Runnable r = (Runnable & java.io.Serializable) () -> { @UnusedThisValue(X) int k = 0; }; }; }
    Runnable m16(int p) { final int Y = 1; return () -> { java.util.function.IntConsumer c = (@UnusedThisValue(X) int q) -> { }; }; }
    Runnable m18(int p) { final int Y = 1; return () -> { record R(int q) { static R k() { return new R(1); } } }; }
    Runnable m19(int p) { final int Y = 1; return () -> { record R(int q) { R() { this(1); } } }; }
    Runnable m20(int p) { final int Y = 1; return () -> { record R(int q) { R k() { return new R(1); } } }; }
    Runnable m21(int p) { final int Y = 1; return () -> { record R(int q) { Runnable k() { return () -> new R(1); } } }; }
    Runnable m22(int p) { final int Y = 1; return () -> { record R(int q) { static Runnable k() { return () -> new R(1); } } }; }
    Runnable m23(int p) { final int Y = 1; return () -> { record R(int q) { static Object k() { return (java.util.function.IntFunction<R>) R::new; } } }; }
    Runnable m24(int p) { final int Y = 1; return () -> { record R(int q) { record Q() { static void f() { new R(1); } } } }; }
    Runnable m25(int p) { final int Y = 1; return () -> { record R(int q) { record Q() { } static void f() { new Q(); } } }; }
    Runnable m26(int p) { final int Y = 1; return () -> { record R(int q) { record Q() { static void f() { new Q(); } } } }; }
    Runnable m27(int p) { final int Y = 1; return () -> { record R(int q) { class Q { } void f() { new Q(); } } }; }
    Runnable m28(int p) { final int Y = 1; return () -> { record R(int q) { class Q { void f() { new Q(); } } } }; }
    Runnable m29(int p) { final int Y = 1; return () -> { record R() { } record T() { static void f() { new R(); } } }; }
    Runnable m30(int p) { final int Y = 1; return () -> { record R() { static void f() { new Object() { }; } } }; }
    Runnable m31(int p) { final int Y = 1; return () -> { record R() { static Object f() { return new R[1]; } } }; }
    Runnable m32(int p) { final int Y = 1; return () -> { interface I { static void f() { class K { } new K(); } } }; }
    Runnable m33(int p) { final int Y = 1; return () -> { interface I { static void f() { class K { K() { } K(int q) { new K(); } } } } }; }
    Runnable m34(int p) { final int Y = 1; return () -> { record R() { static R k = new R(); } }; }
    Runnable m35(int p) { final int Y = 1; return () -> { Runnable r = () -> { record R() { static R k = new R(); } }; }; }
    Runnable m36(int p) { final int Y = 1; return () -> { enum E { P; static E f() { return null; } } }; }
    final int Z = 5;
    Runnable s0(int p) { final int Z = 7; return () -> { @UnusedThisValue(Z) record R(int q) { } }; }
    Runnable s1(int p) { final int Z = 7; return () -> { @UnusedThisValue(Z) class R { } }; }
    Runnable s2(int p) { final int Z = 7; return () -> { @UnusedThisValue(Z) interface R { } }; }
    Runnable s3(int p) { final int Z = 7; return () -> { @UnusedThisValue(Z) enum R { } }; }
    Runnable s4(int p) { final int Z = 7; return () -> { @UnusedThisValue(Z) int k = 0; }; }
    Runnable s5(int p) { final int Z = 7; return () -> { java.util.function.IntConsumer c = (@UnusedThisValue(Z) int q) -> { }; }; }
    Runnable s6(int p) { final int Z = 7; return () -> { final int X = 3; @UnusedThisValue(X) record R(int q) { } }; }
    Runnable s7(int p) { final int Z = 7; return () -> { final int X = 3; @UnusedThisValue(X) int k = 0; }; }
    Runnable s8(int p) { final int Z = 7; return () -> { { final int X = 3; } @UnusedThisValue(X) int k = 0; }; }
    Runnable s9(int p) { final int Z = 7; return () -> { final int V = 3; @UnusedThisValue(V) record R(int q) { } }; }
}
