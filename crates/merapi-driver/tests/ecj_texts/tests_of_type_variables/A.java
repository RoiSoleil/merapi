import java.util.*;
interface I<X> { } class C<X> implements I<X> { } class D<X> implements I<String> { } final class F<X> implements I<X> { }
class T3<T extends I<String>, U extends T, K extends C<String>, O, N extends Number & I<String>, L extends List<String>> {
 boolean a(T t) { return t instanceof C<String>; }
 boolean b(T t) { return t instanceof C<String> c && c != null; }
 Object c(T t) { return (C<String>) t; }
 boolean d(T t) { return t instanceof C<Integer>; }
 boolean e(T t) { return t instanceof I<String>; }
 boolean f(U t) { return t instanceof C<String>; }
 boolean g(K t) { return t instanceof C<String> x && x != null; }
 boolean h(K t) { return t instanceof I<String> x && x != null; }
 boolean i(T t) { return t instanceof C<?> x && x != null; }
 boolean j(T t) { return t instanceof D<?> x && x != null; }
 boolean k(O t) { return t instanceof List<?>; }
 boolean l(L t) { return t instanceof ArrayList<String>; }
 Object m(L t) { return (ArrayList<String>) t; }
 Object n(O t) { return (List<String>) t; }
 boolean p(I<String> t) { return t instanceof C<String>; }
 int q(T t) { return switch (t) { case C<String> z -> 1; default -> 2; }; }
 boolean r(T[] t) { return t instanceof C<String>[]; }
 Object s(T t) { return (C<?>) t; }
 Object u(T t) { return (F<String>) t; }
}
class W<O> {  boolean b(O t) { return t instanceof List<String> x && x != null; } boolean c(Object t) { return t instanceof List<String> x && x != null; }
 int d(Object t) { return switch (t) { case List<String> x -> 1; default -> 2; }; }
 boolean e(O t) { return t instanceof ArrayList<String> x && x != null; } boolean f(Object[] t) { return t instanceof List<String>[] x && x != null; } }
interface Held<V> { }
record Box<V>(V v) implements Held<V> { }
class Inferred<B extends CharSequence, Y extends Held<B>, T extends Y> {
 boolean a(T t) { return t instanceof Box(var s) && s != null; }
 boolean b(T t) { return t instanceof Box<B>(var s) && s != null; }
 int c(T t) { return switch (t) { case Box(var s) -> 1; default -> 2; }; }
}
