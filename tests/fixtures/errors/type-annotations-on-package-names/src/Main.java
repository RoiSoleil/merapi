import java.lang.annotation.*;
import java.util.*;
@Target(ElementType.TYPE_USE) @interface T {}
@Target(ElementType.TYPE_USE) @interface W {}
@Target({ElementType.TYPE_USE, ElementType.LOCAL_VARIABLE}) @interface B {}
class Main {
    Object o;
    Object casts(Object x) {
        o = (@T java.lang.String) x;
        o = (@T java.lang.String[]) x;
        o = (List<@T java.lang.String>) x;
        o = (@T java.util.List<@T java.lang.String>) x;
        o = (@T @W java.lang.String) x;
        o = (@B java.lang.String) x;
        o = (@T java.lang.Object & java.io.Serializable) x;
        o = (Map<? extends @T java.lang.String, ?>) x;
        return (java.lang.@T String) x;
    }
    void creations() {
        o = new @T java.lang.Object();
        o = new @T java.lang.Object() { };
        o = new @T java.lang.Object[1];
        o = new java.lang.Object @T [1];
        o = new ArrayList<@T java.lang.String>();
        o = new @T java.lang.String[] { "" };
    }
    void tests(Object x) {
        boolean b = x instanceof @T java.lang.String;
        b = x instanceof @T java.util.List<?>;
        Main.<@T java.lang.String>g();
        java.util.function.Supplier<Object> f = ArrayList<@T java.lang.String>::new;
    }
    static <X> void g() { }
    List<@T java.lang.String> f;
    void locals(List<@T java.lang.String> p) {
        List<@T java.lang.String> k;
        for (List<@T java.lang.String> s : new ArrayList<List<String>>()) { }
        java.util.function.Function<List<String>, Object> g = (List<@T java.lang.String> x) -> null;
        try { } catch (IllegalStateException | @T java.lang.IllegalArgumentException e) { }
    }
}
