package pool.mixedq;

public class Sub extends pool.mixedp.Base {
    class Inner {
        int x() {
            return m() + Sub.super.m() + n() + Sub.super.n();
        }

        int y() {
            return f + Sub.super.f + g + Sub.super.g;
        }
    }
}
