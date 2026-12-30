import java.util.function.*;
public class InheritedReferences { static class B { } static class C extends B { }
 interface DB { default B m() { return null; } } interface DC { default C m() { return null; } } interface DO<T> { default T m() { return null; } } interface AB { B m(); } interface AC { C m(); } interface T1<T> { T m(); }
 static abstract class KB { public abstract B m(); } static abstract class KC { public abstract C m(); } static abstract class KT<T> { public abstract T m(); } static abstract class KI extends KB implements T1<B> { } interface F1 extends T1<B>, AB { } interface F2 extends AB, T1<B> { }
 static <X extends KB & DB> void a(X x) { Supplier<B> s = x::m; } static <X extends KC & DB> void b(X x) { Supplier<B> s = x::m; } static <X extends KC & DO<B>> void c(X x) { Supplier<B> s = x::m; } static <X extends KT<B> & DB> void d(X x) { Supplier<B> s = x::m; }
 static <X extends KB & AB & DB> void e(X x) { Supplier<B> s = x::m; } static <X extends T1<B> & AB> void f(X x) { Supplier<B> s = x::m; } static <X extends AB & T1<B>> void g(X x) { Supplier<B> s = x::m; }
 static void h(F1 x) { Supplier<B> s = x::m; } static void i(F2 x) { Supplier<B> s = x::m; } static void j(KI x) { Supplier<B> s = x::m; } static void k() { Function<F1, B> f = F1::m; Function<F2, B> g = F2::m; }
 static <T> T ap(Supplier<T> s) { return s.get(); } static <X extends KC & DB> C l(X x) { return ap(x::m); } static <X extends KB & DB> void n(X x) { ap(x::m); Function<X, B> f = X::m; }
 public static void main(String[] z) { } }
