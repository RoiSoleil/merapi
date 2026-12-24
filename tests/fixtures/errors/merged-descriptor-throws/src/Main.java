import java.util.*;import java.util.function.*;
class Main { interface Fn<A> { Object a(A a) throws Exception; }
interface I0<V> { Comparable<Integer> get(String k); }
interface I1<V> extends I0<V> { Integer get(V k) throws Exception; }
interface I2 { Number get(String k) throws java.io.IOException; }
interface C extends I1<String>, I0<String>, I2 {}
static void u(C c) throws Exception {
C q = (p) -> null;
} }
class Other { int i = ""; }
