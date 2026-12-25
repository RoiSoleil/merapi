import java.util.*;import java.util.function.*;import java.util.stream.*;
class K { K(Function<String, Integer> f) { } } class G<X> { G(Function<X, Integer> f) { } } class Mb0 { }
abstract class Main extends Mb0 { static void f(Function<String, Integer> f) { } static void ov(Function<String, Integer> f) { } static void ov(Supplier<String> f) { } static void ov(int i, Runnable r) { } static void ov(int i, Supplier<String> r) { } static <X> void ovg(Function<X, X> f) { } static <X> void ovg(Supplier<X> f) { } static <X> X id(X x) { return x; } static <X, Y> List<Y> mp(List<X> l, Function<? super X, ? extends Y> f) { return null; } static <X, Y> List<Y> mp2(List<X> l, Function<X, Y> f, Function<X, Y> g) { return null; } static <X> void two(List<X> a, Supplier<? extends X> b) { } static void none(Object... o) { } static <X> void va(Function<X, X>... f) { } static void st2(Supplier<Function<String, Integer>> s) { } int inst(int i) { return 1; } static int st(String s) { return 0; }
 void m0(List<String> l, String s, boolean b) { l.stream().map(String::zz); }
 void m4(List<String> l, String s, boolean b) { ov(1, String::zz); }
 void m11(List<String> l, String s, boolean b) { Supplier<Object> q = () -> mp(l, String::zz); }
 void m17(List<String> l, String s, boolean b) { List<Integer> q = mp(l, String::zz); }
 void m21(List<String> l, String s, boolean b) { var q = mp(l, String::zz); }
 void m27(List<String> l, String s, boolean b) { two(l, String::zz); }
 void m64(List<String> l, String s, boolean b) { l.stream().map(Nope::zz); }
 void m68(List<String> l, String s, boolean b) { ov(1, Nope::zz); }
 void m72(List<String> l, String s, boolean b) { new G<String>(Nope::zz); }
 void m76(List<String> l, String s, boolean b) { Runnable q = () -> { f(Nope::zz); }; }
 void m82(List<String> l, String s, boolean b) { Object q = (Function<String, Integer>) Nope::zz; }
 void m86(List<String> l, String s, boolean b) { String q = id(mp(l, Nope::zz)).get(0); }
 void m90(List<String> l, String s, boolean b) { Object q = id(Nope::zz); }
 void m94(List<String> l, String s, boolean b) { st2(() -> Nope::zz); }
 void m98(List<String> l, String s, boolean b) { ov(nope::zz); }
 void m102(List<String> l, String s, boolean b) { f(id(nope::zz)); }
 void m106(List<String> l, String s, boolean b) { G<String> g = new G<>(nope::zz); }
 void m112(List<String> l, String s, boolean b) { Function<String, Integer> q = nope::zz; }
 void m116(List<String> l, String s, boolean b) { mp2(l, nope::zz, nope::zz); }
 void m120(List<String> l, String s, boolean b) { l.sort(Comparator.comparingInt(nope::zz).reversed()); }
 void m124(List<String> l, String s, boolean b) { none(nope::zz); }
 void m156(List<String> l, String s, boolean b) { none(P::hid); }
 void m202(List<String> l, String s, boolean b) { G<String> g = new G<>(Main::inst); }
 void m212(List<String> l, String s, boolean b) { mp2(l, Main::inst, Main::inst); }
 void m216(List<String> l, String s, boolean b) { l.sort(Comparator.comparingInt(Main::inst).reversed()); }
 void m224(List<String> l, String s, boolean b) { l.stream().map(String::valueOf2); }
 void m228(List<String> l, String s, boolean b) { ov(1, String::valueOf2); }
 void m235(List<String> l, String s, boolean b) { Supplier<Object> q = () -> mp(l, String::valueOf2); }
 void m241(List<String> l, String s, boolean b) { List<Integer> q = mp(l, String::valueOf2); }
 void m245(List<String> l, String s, boolean b) { var q = mp(l, String::valueOf2); }
 void m251(List<String> l, String s, boolean b) { two(l, String::valueOf2); }
 void m256(List<String> l, String s, boolean b) { l.stream().map(this::st); }
 void m264(List<String> l, String s, boolean b) { new G<String>(this::st); }
 void m268(List<String> l, String s, boolean b) { Runnable q = () -> { f(this::st); }; }
 void m272(List<String> l, String s, boolean b) { Function<String, Integer> q = this::st; }
 void m277(List<String> l, String s, boolean b) { var q = mp(l, this::st); }
 void m284(List<String> l, String s, boolean b) { none(this::st); }
 void m288(List<String> l, String s, boolean b) { l.stream().map(s::zz); }
 void m292(List<String> l, String s, boolean b) { ov(1, s::zz); }
 void m299(List<String> l, String s, boolean b) { Supplier<Object> q = () -> mp(l, s::zz); }
 void m305(List<String> l, String s, boolean b) { List<Integer> q = mp(l, s::zz); }
 void m309(List<String> l, String s, boolean b) { var q = mp(l, s::zz); }
 void m315(List<String> l, String s, boolean b) { two(l, s::zz); }
 void m325(List<String> l, String s, boolean b) { id(mp(l, String::charAt)); }
 void m334(List<String> l, String s, boolean b) { mp(l, b ? String::charAt : String::charAt); }
 void m342(List<String> l, String s, boolean b) { String q = id(mp(l, String::charAt)).get(0); }
 void m349(List<String> l, String s, boolean b) { va(String::charAt, String::charAt); }
 void m383(List<String> l, String s, boolean b) { mp(l, Integer::parseInt); int zz = "a"; }
 void m391(List<String> l, String s, boolean b) { new K(String::trim); }
 void m396(List<String> l, String s, boolean b) { Runnable q = () -> { f(String::trim); }; }
 void m402(List<String> l, String s, boolean b) { Object q = (Function<String, Integer>) String::trim; }
 void m414(List<String> l, String s, boolean b) { st2(() -> String::trim); }
 void m445(List<String> l, String s, boolean b) { va(Main::st, Main::st); }
 void m513(List<String> l, String s, boolean b) { f(super::zz); }
 void m517(List<String> l, String s, boolean b) { id(mp(l, super::zz)); }
 void m524(List<String> l, String s, boolean b) { Runnable q = () -> { f(super::zz); }; }
 void m530(List<String> l, String s, boolean b) { Object q = (Function<String, Integer>) super::zz; }
 void m534(List<String> l, String s, boolean b) { String q = id(mp(l, super::zz)).get(0); }
 void m540(List<String> l, String s, boolean b) { none(super::zz); }
 void m572(List<String> l, String s, boolean b) { none(Main::<String>st); }
 void m641(List<String> l, String s, boolean b) { f(this::zz); }
 void m645(List<String> l, String s, boolean b) { id(mp(l, this::zz)); }
 void m652(List<String> l, String s, boolean b) { Runnable q = () -> { f(this::zz); }; }
 void m658(List<String> l, String s, boolean b) { Object q = (Function<String, Integer>) this::zz; }
 void m662(List<String> l, String s, boolean b) { String q = id(mp(l, this::zz)).get(0); }
 void m668(List<String> l, String s, boolean b) { none(this::zz); }
 void m676(List<String> l, String s, boolean b) { ov(1, Runnable::run); }
 void m683(List<String> l, String s, boolean b) { Supplier<Object> q = () -> mp(l, Runnable::run); }
 void m693(List<String> l, String s, boolean b) { var q = mp(l, Runnable::run); }
 void m699(List<String> l, String s, boolean b) { two(l, Runnable::run); }
}
