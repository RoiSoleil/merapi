import p.Outer; import p.Outer.*;
class Ok<K> extends Outer<K> { Gen<String> a; Gen<K> m(Gen<?> g) { Gen<String> l = new Gen<>(); Object o = new Gen<String>() { }; return null; } static SG<String> s; class S extends Gen<String> { Gen<Integer> z; } static class St { } class L { void f() { class Lo extends Gen<K> { Gen<Lo> q; } } } }
class Ok2 { Outer<String>.Gen<String> a; Gen r; class In extends Outer<String> { Gen<String> g; class D { Gen<String> h; } } java.util.function.Function<Outer<String>, Object> f = x -> x.new Gen<String>(); Object g = new Outer<String>().new Gen<String>(); }
class Ok3<A> { class G<B> { G<B> x; Ok3<A>.G<B> y; } G<String> g; void z() { new Object() { G<A> k; }; Runnable r = () -> { G<String> v = null; }; } interface I<X> { } class Q implements I<G<A>> { } enum E { A } }
class Ok4 extends Ok3<String> { G<String> g; static void s(Ok4 o) { Ok4.G<String> q = o.g; } }
class Sub extends Outer<String> { } class SubK<X> extends Outer<X> { } class Raw extends Outer { } class SS extends Sub { class Mm { } }
class A1<K> extends Sub.Gen<K> { A1(Sub s) { s.super(); } Sub.Gen<K> a; SubK<K>.Gen<String> b; SS.Gen<Integer> c; Object d = new SS().new Gen<String>(); SubK.Gen e; }
class Main { public static void main(String[] args) { new A1<String>(new Sub()); System.out.println("ok"); } }
