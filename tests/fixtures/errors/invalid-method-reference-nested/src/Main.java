import java.util.*;
import java.util.function.*;
import java.util.stream.*;
class Main {
enum E { A, B, C }
sealed interface S permits P, Q {}
record P(String n, int a) implements S {}
record Q(List<String> l) implements S {}
static class Base { Base(int i) {} Base(String s, Object o) {} static int sm(int i) { return i; } int im(String s) { return 1; } @Deprecated int dep(Object o) { return 2; } }
static class Sub extends Base { Sub() { super(1); } Sub(int i) { this(); } }
static void take(Map<String, Integer> m) {}
static void one(Function<String, Integer> f) {}
static void ov(Runnable r) {}
static void ov(Callable0<String> r) {}
interface Callable0<V> { V call() throws Exception; }
static <X> X id(X x) { return x; }
static <X, Y> List<Y> map(List<X> l, Function<? super X, ? extends Y> f) { return null; }
static <X> void two(X a, Supplier<? extends X> b) {}
static List raw() { return null; }
void m(List<P> ps, Object o, E e, S s, Base b, boolean z) {
{ String s = id(map(id(ps), P::zz)).get(0); }
}
static int t2(int i) { return i; }
static void use(List<String> l) {}
static void use(List<String> l, int i) {}
static void use(List<String> k, List<String> l) {}
static <X> void take2(X a, List<? extends X> l) {}
static class Us { Us(List<String> l) {} }
static class Gu<X> { Gu(List<X> l) {} void x() {} }
}
