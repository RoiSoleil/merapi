class G0<T> { private String s = ""; G0<T> me; static G0<String> st; void a() { this.me.s += "b"; } }
class G1<T> { private String s = ""; G1<T> me; G1<T> get() { return this; } void a() { get().s += "b"; } }
class G2<T> { private String s = ""; G2<T> me; void a() { me.me.s += "b"; } }
class G3<T> { private String s = ""; G3<T> me; static G3<String> st; void a() { G3.st.s += "b"; } }
class G4<T> { private String s = ""; G4<T> me; void a() { me.s += "b"; s += "c"; } }
class G5<T> { private String s = ""; void a(G5 raw) { raw.s += "b"; } }
class G7<T> { private static String s = ""; void a(G7<T> p) { p.s += "b"; } }
class G8<T> { private static String s = ""; G8<T> get() { return this; } void a() { get().s += "b"; } }
class G9<T> { private static String s = ""; void a() { this.s += "b"; } }
class H0 { private static String s = ""; H0 get() { return this; } void a() { get().s += "b"; } }
class H1 { private static String s = ""; void a() { this.s += "b"; } }
class H2 { private String s = ""; H2 get() { return this; } void a() { get().s += "b"; } }
class H3<T> { private String s = ""; class I { void m() { H3.this.s += "b"; } } }
class H4 { private String s = ""; class I { void m() { H4.this.s += "b"; } } }
class H5 { private static class P<X> { private String s = ""; } static class Q extends P<String> { void m() { super.s += "b"; ((P<String>) this).s += "c"; } } }
class H6 { private String s = ""; Runnable r = () -> (s) += "b"; void m() { (s) += "b"; } }
class H7 { private int s; java.util.function.IntConsumer c = x -> s += x; java.util.function.IntUnaryOperator d = x -> { return s += x; }; }
class H8 { private int s; void m(int k) { int j = switch (k) { case 1: yield s++; default: { s++; yield 2; } }; } }
class H9 { private int s; void m(int k) { boolean b = k > 1 && s++ > 1; if (s++ == 1) return; s++; } }
