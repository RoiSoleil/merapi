import java.util.function.Supplier;
public class ConstructorLambdas {
 static class S { Object o; S(Supplier<?> s) { } S() { } }
 class A extends S { A() { super(() -> "" + ConstructorLambdas.this.hashCode()); } }
 class E extends S { E(int i, String t) { super(() -> t + foo() + i); } }
 class E2 extends S { E2(int i, String t) { super(() -> { Supplier<String> u = () -> t + foo() + i; return u; }); Runnable r = () -> foo(); } }
 class G extends S { G(int i) { super(); Supplier<String> s = () -> { Supplier<String> t = () -> foo() + i; return t.get(); }; } }
 class H extends S { { Supplier<String> s = () -> foo(); } H() { } H(int i) { } Supplier<String> t = () -> foo(); }
 class I { class J { J(int k) { Runnable r = () -> { foo(); bar(); }; Runnable q = () -> { new Object() { int z = k; { foo(); bar(); } }; }; } } void bar() { } }
 void loc(String p) { class L { L(int q) { Runnable r = () -> { foo(); p.length(); }; } L() { Supplier<L> n = () -> new L(3); Supplier<L> m = L::new; } } new L(); }
 class N { N() { Supplier<N> n = () -> { foo(); return new N(); }; Supplier<N> m = N::new; Runnable r = ConstructorLambdas.this::foo; Runnable r2 = () -> { Runnable r3 = ConstructorLambdas.this::foo; }; } }
 String foo() { return ""; }
 public static void main(String[] a) { } }
