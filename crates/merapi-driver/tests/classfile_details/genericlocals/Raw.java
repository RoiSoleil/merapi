package genericlocals;
import java.util.*;
import java.util.function.*;
class Raw<A> {
    void raw(A x){ class T<C> { C c; } class Z { T raw; } new Z(); }
    void rawsup(A x){ class T<C> { C c; } class Z extends T { } new Z(); }
    void rawmem(A x){ class T<C> { class U { C c; } } class Z { T.U u; T<String>.U v; } new Z(); }
    void rawret(A x){ class T<C> { C c; } class Z { T f(){ return null; } void g(T t){} T[] h(T[] t){ return t; } } new Z(); }
    void rawloc(A x){ class T<C> { C c; } T t = new T(); T[] u = null; t = null; }
    void loclam(A x){ class T { } T w = new T(); Runnable r = () -> { T q = w; }; r.run(); }
    void loclam2(A x){ class T { } Function<T, T> g = q -> q; g.apply(null); }
    void loclam3(A x){ class T { } Function<T, T> g = (T q) -> { T z = q; return z; }; g.apply(null); }
    void lamin(A x){ Runnable r = () -> { class T { } T v = new T(); T w = v; }; r.run(); }
    void locfor(A x){ class T { } for (T t : new ArrayList<T>()) { T u = t; } T[] k = null; for (T t : k == null ? new ArrayList<T>() : new ArrayList<T>()) {} }
}
