import java.util.function.*;
public class ExactReferences { static class A { } static class B extends A { } interface C { A m(); } interface D { B m(); } static class Im implements C, D { public B m() { return new B(); } }
 static String w(A a) { return "A"; } static String w(B b) { return "B"; } static <T> T ap(Supplier<T> s) { return s.get(); }
 static <X extends C & D> String a(X x) { return w(ap(x::m)); } static <X extends D & C> String b(X x) { return w(ap(x::m)); } static <X extends C & D> String c(X x) { return w(x.m()); }
 public static void main(String[] z) { System.out.println(a(new Im()) + b(new Im()) + c(new Im())); } }
