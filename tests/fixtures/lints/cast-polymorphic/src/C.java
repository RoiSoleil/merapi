import java.lang.invoke.MethodHandle;
import java.lang.invoke.MethodHandles;
import java.lang.invoke.MethodType;
import java.lang.invoke.VarHandle;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.function.Supplier;

class C<T> {
    static String text = "x";
    volatile int count;
    T held;

    static String id(String s) {
        return s;
    }

    static <U> U pick(U u) {
        return u;
    }

    static void varargs(Object... values) {
    }

    String polymorphic() throws Throwable {
        MethodHandle h = MethodHandles.publicLookup()
                .findStaticGetter(C.class, "text", String.class);
        String a = (String) h.invokeExact();
        String b = (String) (h.invokeExact());
        Object c = (Object) h.invoke();
        MethodHandle len = MethodHandles.lookup()
                .findVirtual(String.class, "length", MethodType.methodType(int.class));
        int d = (int) len.invokeExact("abc");
        VarHandle v = MethodHandles.lookup().findVarHandle(C.class, "count", int.class);
        int e = (int) v.get(this);
        boolean f = (boolean) v.compareAndSet(this, 0, 1);
        return a + b + c + d + e + f;
    }

    String others(String s, Integer boxed, int prim, Object o, List<String> list, C<String> cs) {
        String a = (String) id(s);
        String b = "" + (String) s;
        String c = (String) (s == null ? "n" : s);
        String d = (String) pick(s);
        int e = (int) boxed;
        Integer f = (Integer) prim;
        int g = (int) prim;
        byte h = (byte) 1;
        int i = (int) 'a';
        Object j = (Object) null;
        varargs((Object) new Object[0]);
        String k = (String) cs.held;
        T l = (T) held;
        List<String> m = (List<String>) Collections.<String>emptyList();
        ArrayList<String> n = (ArrayList<String>) new ArrayList<String>();
        Supplier<String> p = (Supplier<String>) () -> "x";
        Object q = (Object & java.io.Serializable) s;
        String r = ((String) s).trim();
        String t = (String) list.get(0);
        long u = (long) prim;
        String w = (String) ((String) s);
        return a + b + c + d + e + f + g + h + i + j + k + l + m + n + p + q + r + t + u + w;
    }
}
