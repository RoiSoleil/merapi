package constant_operands;
import java.util.function.*;
public class Main { static final boolean D = false, T = true; static final int K = 7; final boolean it = true; static int n; static boolean ok(Object x) { n++; return x != null; }
 static class A { boolean m(Object x) { return D || ok(x); } } static class B { void m(Object x) { if (T && ok(x)) n++; } } static class C { void m(Object x) { assert D || ok(x); assert T && ok(x) : "m"; } }
 static class E { boolean m(Object x) { boolean z = K == 7 && ok(x); z |= !T || ok(x); while (T && ok(x)) { if (n++ > 40) break; } return !(D || ok(x)) ? T && z : D || !z; } }
 static class F { Object m(Object x) { return "s" + (T && ok(x)) + (D || ok(x)) + (D && ok(x)) + (T || ok(x)); } }
 class G { BooleanSupplier m(Object x) { return () -> it && ok(x); } Supplier<BooleanSupplier> w(Object x) { return () -> () -> it && ok(x); } boolean v(Object x) { return it && ok(x) || D; } }
 public static void main(String[] a) { for (Object x : new Object[] { "s", null }) { G g = new Main().new G(); new B().m(x); new C().m(x); System.out.println(new A().m(x) + " " + new E().m(x) + new F().m(x) + g.m(x).getAsBoolean() + g.w(x).get().getAsBoolean() + g.v(x) + n); } } }
