package q;

import java.lang.annotation.*;

@Target(ElementType.TYPE_USE)
@interface TA {}

class B extends p.A {
    class I {
        void m() {
            B.super.f(new @TA Object());
        }
    }
}
