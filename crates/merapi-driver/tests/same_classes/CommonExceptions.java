import java.util.*;
import java.util.function.*;
public class CommonExceptions { static class A { } static class B extends A { public String toString() { return "[]"; } } static class E extends Exception { }
 interface N { default A m() { return null; } } static abstract class K<T> { public abstract T m() throws E; }
 interface Mm<T> { default B m() throws E { return null; } } static abstract class Kb { public abstract B m(); }
 static class I1 extends K<B> implements N { public B m() { return new B(); } } static class I2 extends Kb implements Mm<B> { public B m() { return new B(); } }
 static <X extends K<B> & N> Object a(X x) { Supplier<B> s = x::m; x.m(); return s.get(); }
 static <X extends Kb & Mm<B>> Object b(X x) { Supplier<B> s = x::m; x.m(); return s.get(); }
 public static void main(String[] a) { System.out.println(a(new I1()) + " " + b(new I2())); } }
