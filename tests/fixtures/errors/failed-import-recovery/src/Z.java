import nope.Missing;
import nope.Other;
import java.util.NoSuch;

public class Z extends Missing implements Other {
    Missing m = new Missing();
    NoSuch n;
    Missing.Inner i;
    void f() {
        Runnable r = () -> {};
        m.foo(() -> 1, Z::f);
        Missing.stat(x -> x);
        new Missing().go(x -> x);
        Other.Deep d = null;
        int k = m.size;
        String s = Missing.NAME;
        g(() -> 1);
        undefinedMethod(() -> 1, Z::f);
        zz.foo(x -> x);
        Object o = new Nope2(() -> 1);
        this.nothing(() -> {});
    }
    void g(Runnable r) {}
}
