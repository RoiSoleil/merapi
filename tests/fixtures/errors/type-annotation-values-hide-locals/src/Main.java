import java.util.*;
import java.util.function.*;
import java.lang.annotation.*;
@Target({ElementType.TYPE_USE, ElementType.FIELD, ElementType.METHOD, ElementType.PARAMETER, ElementType.LOCAL_VARIABLE, ElementType.TYPE, ElementType.TYPE_PARAMETER}) @interface A { int value(); }
class Main {
    void m() {
        final int Z = 9;
        @A(Z) int a;
        Object u = (@A(Z) Object) null;
        List<@A(Z) String> l = new ArrayList<@A(Z) String>();
        boolean b = u instanceof @A(Z) String;
        Function<Object, Object> f = (@A(Z) Object v) -> v;
        Supplier<Object> s = @A(Z) Object::new;
        Object o = new @A(Z) Object();
        new @A(Z) Object() { };
        new Object() { @A(Z) int k; @A(Z) void m(@A(Z) int p) { } @A(Z) class I<@A(Z) T> extends @A(Z) Object { } List<@A(Z) String> g; };
        @A(Z) class Q { @A(Z) int k; @A(Z) void m(@A(Z) int p) { } }
        class R<@A(Z) T extends @A(Z) Object> extends ArrayList<@A(Z) String> implements @A(Z) Runnable { public void run() { } }
        this.<@A(Z) String>g();
        Object arr = new @A(Z) int @A(Z) [1];
        for (@A(Z) int i = 0; i < 1; i++) { }
        for (@A(Z) int i : new int[0]) { }
        try { } catch (@A(Z) RuntimeException e) { }
        if (u instanceof @A(Z) String t) { }
        switch (u) { case @A(Z) String t -> { } default -> { } }
    }
    <T> void g() { }
    void scopes(final int q) {
        class L { static final int K = 1; }
        Object u = (@A(q) Object) null;
        u = (@A(L.K) Object) u;
        Runnable r = () -> { final int V = 3; Object o = (@A(V) Object) null; };
        class N { Object o = (@A(L.K) Object) null; }
    }
    Function<Object, Object> f = x -> { final int V = 3; return (@A(V) Object) x; };
    static { final int B = 1; { final int C = 1; Object o = new @A(C) Object(); o = (@A(B) Object) o; } }
}
