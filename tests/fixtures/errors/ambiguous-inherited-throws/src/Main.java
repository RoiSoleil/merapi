import java.util.*;import java.util.function.*;
class Main { interface Fn<A> { Object a(A a) throws Exception; }
interface I0<V> { V get(String k); }
interface I1<V> extends I0<V> { V get(V k); }
interface I2<V> { V get(V k) throws java.io.IOException; }
static abstract class C implements I0<String>, I1<String>, I2<String> {}
static void u(C c) throws Exception {
var v = c.get("k"); System.out.println(v);
} }
