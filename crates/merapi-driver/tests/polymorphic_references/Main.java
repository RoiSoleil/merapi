import java.io.*;
import java.lang.invoke.*;
import java.util.*;
import java.util.function.*;

public class Main {
    interface Call { Object apply(Object receiver) throws Throwable; }
    interface Exact { int apply(String receiver) throws Throwable; }
    interface Discard { void apply(String receiver) throws Throwable; }
    interface Boxed { Integer apply(String receiver) throws Throwable; }
    interface Two { long apply(int a, long b) throws Throwable; }
    interface None { String apply() throws Throwable; }
    interface Many { Object apply(Object... values) throws Throwable; }
    interface Generic<A, R> { R apply(A a) throws Throwable; }
    interface GenericMethod { <T extends Number> T apply(T a) throws Throwable; }
    interface Bounded<A extends Number & Comparable<A>, R> { R apply(A a) throws Throwable; }
    interface Kept extends Serializable { Object apply(Object receiver) throws Throwable; }
    interface Action { Object run() throws Throwable; }

    static MethodHandle handle;
    static int count;

    static MethodHandle next() { count++; return handle; }
    static long sum(int a, long b) { return a + b; }
    static String text() { return "text"; }
    static Object id(Object o) { return "id" + o; }
    static Number number(Number n) { return n; }
    static String join(Object... v) { return Arrays.toString(v); }

    static void show(String name, Action a) {
        try {
            System.out.println(name + " " + a.run());
        } catch (Throwable t) {
            System.out.println(name + " " + t.getClass().getName());
        }
    }

    static <A, R> R call(Generic<A, R> g, A a) throws Throwable { return g.apply(a); }

    static <A extends Number & Comparable<A>> Object bounded(MethodHandle h, A a) throws Throwable {
        Bounded<A, Object> b = h::invoke;
        return b.apply(a);
    }

    public static void main(String[] args) throws Throwable {
        MethodHandles.Lookup l = MethodHandles.lookup();
        MethodHandle length = l.findVirtual(String.class, "length", MethodType.methodType(int.class));
        MethodHandle sum = l.findStatic(Main.class, "sum", MethodType.methodType(long.class, int.class, long.class));
        MethodHandle text = l.findStatic(Main.class, "text", MethodType.methodType(String.class));
        MethodHandle id = l.findStatic(Main.class, "id", MethodType.methodType(Object.class, Object.class));
        MethodHandle number = l.findStatic(Main.class, "number", MethodType.methodType(Number.class, Number.class));
        MethodHandle join = l.findStatic(Main.class, "join", MethodType.methodType(String.class, Object[].class));
        handle = length;
        Call c = length::invoke;
        show("call", () -> c.apply("abc"));
        Call cx = length::invokeExact;
        show("callExact", () -> cx.apply("abc"));
        Exact e = length::invokeExact;
        show("exact", () -> e.apply("abcd"));
        Exact e2 = length::invoke;
        show("exactInvoke", () -> e2.apply("abcd"));
        Discard d = length::invoke;
        show("discard", () -> { d.apply("a"); return "ok"; });
        Discard dx = length::invokeExact;
        show("discardExact", () -> { dx.apply("a"); return "ok"; });
        Boxed b = length::invoke;
        show("boxed", () -> b.apply("abcde"));
        Two t = sum::invokeExact;
        show("two", () -> t.apply(1, 2L));
        None n = text::invokeExact;
        show("none", () -> n.apply());
        Many m = join::invoke;
        show("many", () -> m.apply("a", "b"));
        Many mx = join::invokeExact;
        show("manyExact", () -> mx.apply("a", "b"));
        Generic<String, Integer> g = length::invoke;
        show("generic", () -> g.apply("ab"));
        Generic<? super String, ? extends Number> gw = length::invoke;
        show("wildcard", () -> gw.apply("ab"));
        Generic<Object, Object> gi = id::invokeExact;
        show("genericExact", () -> gi.apply("ab"));
        GenericMethod gm = number::invoke;
        show("genericMethod", () -> gm.apply(4));
        show("inferred", () -> Main.<String, Integer>call(length::invoke, "abcdef"));
        show("inferredTarget", () -> { Object o = call(length::invoke, "abcdef"); return o; });
        show("bounded", () -> bounded(number, 9));
        Call side = next()::invoke;
        show("side", () -> side.apply("a") + " " + side.apply("bb") + " " + count);
        Call cast = (Call) (length::invoke);
        show("cast", () -> cast.apply("abc"));
        show("null", () -> { MethodHandle none = null; Call x = none::invoke; return x; });
        Supplier<String> supplier = text::invoke;
        show("supplier", () -> supplier.get());
        Runnable run = text::invoke;
        show("runnable", () -> { run.run(); return "ok"; });
        show("arguments", () -> ((Generic<Object[], Object>) join::invokeWithArguments).apply(new Object[] {"x"}));
        show("serial", () -> { Kept k = length::invoke; return k.apply("abc"); });
        show("intersection", () -> ((Call & Serializable) length::invoke).apply("abc"));
        show("written", () -> {
            Kept k = length::invoke;
            var replace = k.getClass().getDeclaredMethod("writeReplace");
            replace.setAccessible(true);
            return replace.invoke(k);
        });
    }
}
