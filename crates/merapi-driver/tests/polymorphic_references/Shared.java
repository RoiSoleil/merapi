import java.io.Serializable;
import java.lang.invoke.*;
public class Shared {
    interface Call { Object apply(Object receiver) throws Throwable; }
    interface Discard { void apply(String receiver) throws Throwable; }
    interface Kept extends Serializable { Object apply(Object receiver) throws Throwable; }
    interface Bounded<A extends Number & Comparable<A>> { Object apply(A a) throws Throwable; }
    interface Generic<A, R> { R apply(A a) throws Throwable; }
    interface Cas { boolean cas(Shared m, int a, int b); }
    interface Set { void set(Shared m, int v); }
    interface Get { Object get(Shared m); }
    interface Unbound { Object get(MethodHandle m, Object v) throws Throwable; }
    int value = 1;
    static Object id(Object o) { return "id" + o; }
    static <A extends Number & Comparable<A>> Object bounded(MethodHandle h, A a) throws Throwable { Bounded<A> b = h::invokeExact; return b.apply(a); }
    static <A, R> R call(Generic<A, R> g, A a) throws Throwable { return g.apply(a); }
    public static void main(String[] args) throws Throwable {
        MethodHandles.Lookup l = MethodHandles.lookup();
        MethodHandle id = l.findStatic(Shared.class, "id", MethodType.methodType(Object.class, Object.class));
        VarHandle h = l.findVarHandle(Shared.class, "value", int.class);
        Shared m = new Shared();
        Call c = id::invoke, x = id::invokeExact;
        Discard d = id::invoke; d.apply("a");
        Kept k = id::invoke;
        Generic<String, Object> g = id::invoke;
        Cas s = h::compareAndSet; Set t = h::setVolatile; Get e = h::getAcquire;
        System.out.println(c.apply(1) + " " + x.apply(2) + " " + k.apply(3) + " " + g.apply("4"));
        System.out.println(s.cas(m, 1, 5) + " " + e.get(m)); t.set(m, 7); System.out.println(e.get(m));
        Object z = call(id::invoke, "z");
        System.out.println(z);
        System.out.println(((Call & Serializable) id::invoke).apply("y"));
        MethodHandle n = l.findStatic(Shared.class, "id", MethodType.methodType(Object.class, Object.class)).asType(MethodType.methodType(Object.class, Number.class));
        System.out.println(bounded(n, 4));
    }
}
