class ReferencesToDefaults { static class B { } interface Zz<T> { T cur(); } interface Bz { default B cur() { return null; } } static abstract class Ab { public abstract B cur(); }
 static <X extends Ab & Zz<B>> Object a(X x) { java.util.function.Supplier<Object> s = x::cur; return s; }
 static <X extends Ab & Zz<B> & Bz> Object b(X x) { java.util.function.Supplier<Object> s = x::cur; return s; } }
