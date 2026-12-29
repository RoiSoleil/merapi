import java.util.function.*;
class CovariantDispatch { static class B { } static class C extends B { } interface Df { default B cur() { return new B(); } } interface Ab2 { B cur(); } static abstract class K { public abstract C cur(); } static class I extends K implements Df, Ab2 { public C cur() { return new C(); } }
 static String w(B b) { return "B"; } static String w(C c) { return "C"; }
 static <X extends K & Df> String a(X x) { return w(x.cur()); } static <X extends K & Ab2 & Df> String b(X x) { return w(x.cur()); } static String d(I x) { return w(x.cur()); }
 public static void main(String[] a) { System.out.println(a(new I()) + b(new I()) + d(new I())); } }
