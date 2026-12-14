package annolambda;
import java.lang.annotation.ElementType;
import java.lang.annotation.Retention;
import java.lang.annotation.RetentionPolicy;
import java.lang.annotation.Target;

class G {
    @Retention(RetentionPolicy.RUNTIME)
    @Target(ElementType.TYPE_USE)
    @interface A {}

    @Retention(RetentionPolicy.RUNTIME)
    @Target(ElementType.TYPE_USE)
    @interface B {}

    void use(int... v) {}

    void m() {
        int a = 0, b = 1;
        Runnable r = () -> {
            @A int x = 0;
            @B int y = 0, z = 0;
            use(x, y, z);
        };
        r.run();
        use(a, b);
    }

    void n() {
        int a = 0, b = 1, c = 2, d = 3;
        Runnable r = () -> {
            @B int y = 0, z = 0;
            @A int x = 0;
            use(x, y, z);
        };
        r.run();
        use(a, b, c, d);
    }

    void p() {
        int a = 0, b = 1, c = 2, d = 3;
        Runnable r = () -> {
            @B int y = a, z = b;
            @A int x = c + d;
            use(x, y, z);
        };
        r.run();
    }

    void q() {
        int a = 0, b = 1, c = 2, d = 3, e = 4, f = 5, g = 6, h = 7;
        Runnable r = () -> {
            @A int x = a + b + c + d + e + f + g + h;
            @B int y = 0, z = 0;
            use(x, y, z);
        };
        r.run();
    }

    void obj(Object... v) {}

    void s() {
        int a = 0, b = 1, c = 2, d = 3;
        Runnable r = () -> {
            java.lang.@B Object y = a, z = b;
            @A int x = c + d;
            int @B [] u = null, w = null;
            obj(x, y, z, u, w);
        };
        r.run();
    }

    void t() {
        int a = 0, b = 1, c = 2, d = 3, e = 4, f = 5;
        Object o = null;
        Runnable r = () -> {
            @A int x = 0;
            java.lang.@B Object y = o, z = o;
            obj(x, y, z);
        };
        r.run();
        use(a, b, c, d, e, f);
    }

    void u() {
        int a = 0, b = 1, c = 2, d = 3, e = 4, f = 5;
        Runnable r = () -> {
            java.lang.@B Object y = null, z = null;
            @A int x = 0;
            obj(x, y, z);
        };
        r.run();
        use(a, b, c, d, e, f);
    }
}
