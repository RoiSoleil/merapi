import java.util.function.*;
class LocalInLambda {
    int f;
    void m(int p) {
        Runnable a = () -> { class A { } };
        Runnable b = () -> { record R(int q) { } interface I { } };
        Runnable c = () -> { Runnable d = () -> { class A { } new A(); }; };
        Runnable e = () -> { class A { int g() { return p; } } };
        Supplier<Object> s = () -> new Object() { class A { } };
        Runnable z = () -> { class A { class B { void h() { class C { } } } } class D extends A { } };
        Runnable y = () -> { if (p > 0) { class A { } } };
        Runnable x = () -> { enum E { X } };
        Runnable w = () -> { enum E { X { } } };
    }
    static void s(int p) {
        Runnable a = () -> { class A { int g() { return p; } } new A(); };
        Runnable b = () -> { class A { } enum E { X } };
    }
    static void t() {
        IntFunction<Supplier<Integer>> a = v -> () -> { class L { int g() { return v; } } return new L().g(); };
        IntFunction<Supplier<Integer>> b = v -> () -> { class L { int g() { return v; } } return 1; };
    }
    LocalInLambda() {
        int u = f, v = 2;
        Runnable o = () -> { System.out.println(v); class K { int g() { return u + v; } class M { int h() { return u; } } } };
        Runnable n = () -> { Runnable i = () -> { class K { int g() { return u; } } }; };
        Runnable q = () -> { class K { int g() { return f; } } new K(); };
    }
}
