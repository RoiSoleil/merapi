import static q.Y1.s;
import static q.Y2.*;
import q.*;

class Conversions {
    Runnable assigned(Y3 y) {
        return y;
    }

    Object cast(Y4 y) {
        return (Runnable) y;
    }

    Object castFrom(Runnable r) {
        return (Y5) r;
    }

    boolean compared(Y6 y, Y7 z) {
        return y == z;
    }

    Object conditional(boolean b, Y8 y) {
        return b ? y : null;
    }

    void printed(Y9 y) {
        System.out.println(y);
    }

    static void f(Object o) {
    }

    static void f(I1 i) {
    }

    void overloaded(Y10 y) {
        f(y);
    }

    static void g(Object o) {
    }

    static void g(Y11 y) {
    }

    void specific() {
        g(null);
    }

    I2 lambda() {
        return () -> {
        };
    }

    I3 reference() {
        return Conversions::new;
    }

    void array(Y12 y) {
        Object[] a = y;
    }

    void primitive(Y13 y) {
        int i = y;
    }

    void twice(Y14 y) {
        Runnable r = (Runnable) y;
        Runnable s = y;
    }
}
