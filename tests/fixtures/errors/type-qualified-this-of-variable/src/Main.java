import java.util.function.IntFunction;
import java.util.function.Supplier;

class Main {
    int count;
    int[] arr;
    Main self;

    void a() { Object o = count.this; }
    void b() { Object o = self.this.count; }
    void c() { self.super.toString(); }
    void d() { System.out.this.println(""); }
    void e() { System.out.super.println(""); }
    void f() { int k = arr.length.this; }
    void g() { Object o = zz.this; o = zz.yy.this; o = zz.super.toString(); }
    void h(int p) { p.this.foo(); p.super.foo(); }
    void i() { Supplier<Object> f = count::new; f = zz::new; f = Main.zz::new; }
    void j() { IntFunction<int[]> f = count[]::new; }
    void k() { Object o = java.lang.this; o = java.lang.String.this; }
}
