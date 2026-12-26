import java.lang.annotation.ElementType;
import java.lang.annotation.Retention;
import java.lang.annotation.RetentionPolicy;
import java.lang.annotation.Target;
import java.util.List;
import java.util.function.Function;
import java.util.function.Supplier;

class Main {
    @Target(ElementType.TYPE_USE)
    @Retention(RetentionPolicy.RUNTIME)
    @interface A {
        int value() default 0;
    }

    class In {
        class Deep {
        }
    }

    static class Sn {
        class Di {
        }
    }

    static class G<X> {
        class Gi {
        }
    }

    interface I<X> {
    }

    static <Q> Q id(Object q) {
        return null;
    }

    static <Q> Function<Object, Object> same() {
        return x -> x;
    }

    static class Made<X> {
        <Q> Made() {
        }
    }

    boolean tests(Object o) {
        return o instanceof Main.In.@A Deep
                || o instanceof @A In
                || o instanceof @A In.@A(2) Deep
                || o instanceof Main.In.@A Deep @A(3) []
                || o instanceof Main.@A In[] @A(4) [];
    }

    Object casts(Object o) {
        Object a = (Main.@A In.@A(2) Deep) o;
        Object b = (@A In) o;
        Object c = (Main.Sn.@A Di) o;
        Object d = (Main.@A G<Main.@A(2) In>.@A(3) Gi) o;
        Object e = (List<Main.In.@A Deep>) o;
        Object f = (Runnable & I<Main.@A In>) o;
        return a == b || c == d || e == f;
    }

    void calls() {
        Object a = Main.<Main.In.@A Deep>id(null);
        Function<Object, Object> b = Main.<Main.@A In>same()::apply;
        Object c = new <Main.Sn.@A Di>Made<String>();
        Supplier<Object> d = Made<Main.Sn.@A Di>::<Main.@A In>new;
    }

    void locals(Object o) {
        @A In v = null;
        @A In.@A(2) Deep w = null;
        for (@A In x : new In[0]) {
            System.out.println(x);
        }
        if (o instanceof @A In p && p != v) {
            System.out.println(w);
        }
    }

    public static void main(String[] args) {
        Main m = new Main();
        m.calls();
        m.locals(m.new In());
        System.out.println(m.tests(m.new In().new Deep()) + " " + m.tests("") + " " + m.casts(null));
    }
}
