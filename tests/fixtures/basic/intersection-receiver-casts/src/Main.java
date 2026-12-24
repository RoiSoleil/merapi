import java.util.*;
class Hid { public int f; public int m() { return 1; } }
interface HidI { default int d() { return 2; } }
class Pub extends Hid implements HidI { }
class Sib extends Hid implements HidI { }
public class Main {
    static int a() { return List.of(new Pub(), new Sib()).get(0).d(); }
    static int b() { return List.of(new Pub(), new Sib()).get(0).m(); }
    static int c() { int s = 0; for (var x : List.of(new Pub(), new Sib())) s += x.d() + x.f; return s; }
    static <T extends Hid & HidI> int e(List<T> l) { return l.get(0).d() + l.get(0).f; }
    static <T extends Hid & HidI> int g(T l) { return l.d() + l.f; }
    static <T extends Object & HidI> int h(List<T> l) { return l.get(0).d(); }
    static <T extends Object & HidI & Comparable<T>> int i(List<T> l) { return l.get(0).compareTo(l.get(1)); }
    public static void main(String[] x) { System.out.println(a() + b() + c()); }
    static int j(boolean b) {
        return (b
            ? new Pub()
            : new Sib())
            .d();
    }
    static java.util.function.Supplier<Integer> k(List<Pub> a, List<Sib> b) {
        var x = List.of(a.get(0), b.get(0)).get(0);
        return x::d;
    }
}
