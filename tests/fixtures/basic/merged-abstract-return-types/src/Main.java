import java.util.*;
import java.util.function.*;
class Main {
    static class R4 { interface A { List<String> g(); } interface B { List g(); } interface D { Collection<String> g(); } interface C extends A, B, D { } static String u(C c) { String s = c.g().get(0); return s; } }
    static class M173 { interface I0 { Collection g(String s); } interface I1 { Collection<String> g(String s); } interface I2<X> { Iterable<X> g(String s); } interface D extends I0, I1 { } }
    static class H { interface D { Object g(); } interface E { CharSequence g(); } interface C { String g(); } static <Z extends D & E & C> int t(Z z) { Supplier<String> s = z::g; return z.g().length() + s.get().length(); } }
    static class I { interface I0<X> { Iterable<X> g(String s); } interface I1 { List<String> g(String s); } interface I2 { Object g(String s); } static <Z extends I0 & I1 & I2> List<String> u(Z c) { Function<String, List<String>> f = c::g; return f.apply("a"); } }
    static class KK implements H.D, H.E, H.C { public String g() { return "kk"; } }
    static class LL implements I.I0<String>, I.I1, I.I2 { public List<String> g(String s) { return List.of(s, "b"); } }
    static class CC implements R4.C { public List<String> g() { return List.of("c"); } }
    public static void main(String[] args) { System.out.println(R4.u(new CC()) + H.t(new KK()) + I.u(new LL())); }
}
