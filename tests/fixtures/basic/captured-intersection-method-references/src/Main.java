import java.util.*;
import java.util.function.*;
public class Main {
  static abstract class A { public String a() { return "a"; } }
  interface B { boolean g(); default String s(Object o) { return "s"; } }
  static class C extends A implements B { public boolean g() { return true; } }
  static <R extends A & B> long f(List<? extends R> xs) { return xs.stream().filter(B::g).count(); }
  static <R extends A & B> long h(List<R> xs) { return xs.stream().filter(B::g).count(); }
  static <R extends A & B> long a(List<? extends R> xs) { return xs.stream().map(A::a).count(); }
  static <R extends A & B, S extends R> long s(List<? extends S> xs) { return xs.stream().filter(B::g).map(x -> x.a()).count(); }
  static <R extends A> void one(List<? extends R> xs) { xs.forEach(Main::take); }
  static <R extends A & B> void arg(List<? extends R> xs) { for (R x : xs) takeB(x); }
  static <R extends A & B> void cast(List<? extends R> xs) { Predicate<R> p = (Predicate<R> & java.io.Serializable) B::g; for (R r : xs) System.out.println(p.test(r)); }
  static <R extends A & B> void bound(List<? extends R> xs) { Supplier<Boolean> p = xs.get(0)::g; System.out.println(p.get()); Function<Object, String> q = xs.get(0)::s; System.out.println(q.apply(1)); }
  static class Box<X extends B> { X x; void each(Predicate<? super X> p) { System.out.println(p.test(x)); } }
  static class BoxA<X extends A> { X x; void each(Predicate<? super X> p) { System.out.println(p.test(x)); } }
  static void w(Box<? extends A> b) { b.each(B::g); }
  static void v(BoxA<? extends B> b) { b.each(B::g); }
  static void take(A a) { System.out.println(a.a()); }
  static void takeB(B a) { System.out.println(a.g()); }
  public static void main(String[] a) {
    List<C> l = List.of(new C());
    System.out.println(h(l)); System.out.println(f(l)); System.out.println(a(l)); System.out.println(s(l));
    one(l); arg(l); cast(l); bound(l);
    Box<C> b = new Box<>(); b.x = new C(); wildc(b); w(b); BoxA<C> c = new BoxA<>(); c.x = b.x; v(c);
  }
  static <T extends A> void wildc(Box<? extends B> b) { b.each(B::g); }
}
