import java.util.*;
import p.*;
class Main {
    void a() { List.of(Pub.a(), Pub.b()).forEach(x -> System.out.println(x.d())); }
    void b() { List.of(Pub.a(), Pub.b()).forEach(x -> System.out.println(x.m())); }
    void c() { var x = List.of(Pub.a(), Pub.b()).get(0); x.d(); }
    void d() { List.of(Pub.a(), Pub.b()).get(0).d(); }
    void e() { for (var x : List.of(Pub.a(), Pub.b())) x.d(); }
    void f() { Pub.gen().d(); }
    void g() { List.of(Pub.a(), Pub.b()).forEach(x -> { Runnable r = x::d; }); }
    void h(boolean b) { (b ? Pub.a() : Pub.b()).d(); }
    void i(boolean b) { var x = b ? Pub.a() : Pub.b(); x.d(); x.vis(); }
    void j() { List.of(Pub.a(), Pub.b()).stream().map(x -> x.d()).toList(); }
    void k() { List.of(Pub.a(), Pub.b()).forEach(x -> { var y = x; y.d(); }); }
    void l() { List.of(Pub.a(), Pub.b()).forEach(x -> { Runnable r = x::vis; }); }
    <T extends Vis & java.io.Serializable> void n(T t) { java.util.function.Supplier<String> r = t::vis; }
    void o(boolean b) { Runnable r = (b ? Pub.a() : Pub.b())::d; }
}
