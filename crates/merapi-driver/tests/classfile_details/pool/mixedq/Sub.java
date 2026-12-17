package pool.mixedq;

public class Sub extends pool.mixedp.Base {
    private int priv() {
        return 5;
    }

    class Inner {
        int x() {
            return m() + Sub.super.m() + n() + Sub.super.n();
        }

        int y() {
            return f + Sub.super.f + g + Sub.super.g;
        }

        int a() {
            return Sub.super.m(Sub.this.priv());
        }

        int c() {
            return Sub.super.m(f);
        }

        int d() {
            return Sub.super.m(sm(f));
        }
    }
}
