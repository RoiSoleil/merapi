package synthparams;
import java.util.function.*;
class R {
    interface V { String f(String a, String... b); }
    static String join(String a, String... b) { return a; }
    String inst(String... b) { return ""; }
    void m() {
        Function<String, String> f = R::join;
        BiFunction<String, String, String> g = R::join;
        Function<R, String> h = R::inst;
        BiFunction<R, String, String> k = R::inst;
        Supplier<String> s = new R()::inst;
    }
    <T extends Runnable & Supplier<String>> void inter(T t) {
        Supplier<String> s11 = t::get;
    }
    class In { private In() {} }
    private class PIn { PIn() {} }
    Object mk() { return new In(); }
    Object mk2() { return new PIn(); }
    void loc(int cap) {
        class L { L() { System.out.println(cap); } }
        Runnable r = new Runnable() { public void run() {} };
        new L();
    }
    static void sloc() {
        class SL { }
        Runnable r = new Runnable() { public void run() {} };
    }
}
