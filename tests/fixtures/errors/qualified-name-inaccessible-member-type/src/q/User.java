package q;

import java.util.function.Function;
import java.util.function.Supplier;

class User {
    Supplier<Object> s = p.A.Hidden::new;
    Supplier<Object> t = p.A.Pkg::new;
    Runnable r = p.A.Hidden::foo;
    Function<Integer, Object> a = p.A.Hidden[]::new;
    Object c = p.A.Hidden.class;
    void m() {
        p.A.Hidden.foo();
        p.A.Pkg.foo();
    }
}
