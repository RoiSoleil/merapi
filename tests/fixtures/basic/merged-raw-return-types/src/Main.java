import java.util.*;
class Main {
    interface R5A { Collection<String> g(); } interface R5B { List g(); } interface R5D { List<String> g(); } interface R5C extends R5A, R5B, R5D { } static void r5(R5C c) { String s = c.g().get(0); }
    interface J0 { Collection g(String s); } interface J1 { Collection<String> g(String s); } interface J2<X> { Iterable<X> g(String s); } interface JD extends J0, J1 { } interface JC extends JD, J2 { } static void mr173(JC c) { c.g("a").iterator().next().length(); }
    interface K0 { List g(); } interface K1 { Object g(); } interface K2 { List<String> g(); } interface KC extends K0, K1, K2 { } static void mr175(KC c) { for (String s : c.g()) { } }
}
