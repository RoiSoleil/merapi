import java.lang.annotation.*;
import java.util.*;

@Target(ElementType.TYPE_USE) @interface T {}
@Target(ElementType.TYPE_USE) @interface W {}

class Main {
    static class A { class I { } static class S { class J { } } }

    @T java.util.List<String> f;
    @T java.util.List<String>[] g;
    @T java.lang.String[] h;
    List<@T A.S> l;

    @T java.lang.String m(@T java.lang.String p, List<@T A.S> q) { return null; }

    void expressions(Object o) {
        o = (@T A.I) o;
        o = (@T A.S) o;
        o = (@T @W A.S[]) o;
        o = (@T A.S.J) o;
        o = (A.@T S.J) o;
        o = (A.@T S) o;
        o = (java.util.@T Map.Entry<String, String>) o;
        o = new @T A.S();
        o = new @T A.S() { };
        o = new @T A.S[1];
        boolean b = o instanceof @T A.S;
    }
}
