package p;

import java.util.Objects;

class Outer {
    class Super {
        {
            Objects.requireNonNull(Outer.this);
        }
    }

    static class Inner extends Outer.Super {
        Inner(Outer t) {
            t.super();
        }

        Outer this$0 = null;

        void foo() {
            this$0 = new Outer();
        }
    }
}
