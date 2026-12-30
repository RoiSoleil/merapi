class ReferencesToCovariant { static class B { } static class C extends B { } interface Df { default B cur() { return new B(); } } static abstract class K { public abstract C cur(); }
 static <X extends K & Df> C a(X x) { return x.cur(); } static <X extends K & Df> void m(X x) { java.util.function.Supplier<Object> s = x::cur; } }
