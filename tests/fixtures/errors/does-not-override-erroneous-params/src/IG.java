import java.util.List;
interface H1 { void a(); void b(); }
class H2 implements H1 { }
class H3 implements List<String> { }
class H4<T extends java.util.Collection<T>> implements List<T.Missing> { }
interface Y0 { void run(); }
class Z1<T> implements Y0<T.Missing> { }
interface Y1<T> { void run(); }
class Z2<T> implements Y1<T.Missing, Missing2> { }
interface Y2<T> { void m(T x); }
class R2<T> implements Y2<T.Missing> { }
