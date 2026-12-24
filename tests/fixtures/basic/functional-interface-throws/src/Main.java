import java.util.function.*;
class Main { interface I0<V> { Integer get(String k); } interface I1<V> { Integer get(V k) throws Exception; } interface C extends I1<String>, I0<String> { }
 interface J0 { void m() throws Exception; } interface J1 { void m() throws java.io.IOException; } interface J extends J0, J1 { } interface K0 { void m() throws Exception; } interface K1 { void m(); } interface K extends K0, K1 { }
 interface G0<X extends Throwable> { void m() throws X; } interface G extends G0<Exception>, K1 { }
 void u() { C q = p -> 1; J j = () -> { }; K k = () -> { }; G g = () -> { }; k.m(); g.m(); } }
