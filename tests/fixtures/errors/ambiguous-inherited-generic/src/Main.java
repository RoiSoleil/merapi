import java.util.*;import java.util.function.*;
class Main { interface Fn<A> { Object a(A a) throws Exception; }
interface I0<V> { int get(V k); }
interface I1<V> { <Q> int get(V k) throws java.io.IOException; }
interface I2 { int get(String k); }
static abstract class C implements I0<String>, I1<String>, I2 {}
static void u(C c) throws Exception {
Fn<String> s = c::get;
} }
