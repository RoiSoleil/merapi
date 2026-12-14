public class Main {
    private int a;
    private static int s;
    private Main() {}
    private Main(int x) { a = x; }
    private int m() { return a; }
    static class B {
        private int b;
        private B() {}
        int f(Main o) { o.a++; return o.m() + s; }
        Main g() { return new Main(); }
        Main h() { s = 3; return new Main(1); }
    }
    B make() { B x = new B(); x.b += 2; return x; }
    Runnable r() { return () -> { a = 1; new B().b--; }; }
    class C {
        private C() { s++; }
        int k() { return a + m(); }
    }
    C c() { return new C(); }
    public static void main(String[] args) {
        Main o = new Main(4);
        B b = o.make();
        o.r().run();
        System.out.println(b.f(o) + " " + b.g().a + " " + b.h().a + " " + o.c().k() + " " + s);
    }
}
