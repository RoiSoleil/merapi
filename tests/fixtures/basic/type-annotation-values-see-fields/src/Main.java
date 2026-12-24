import java.lang.annotation.*;
import java.util.function.*;

public class Main {
    @Retention(RetentionPolicy.RUNTIME) @Target(ElementType.TYPE_USE) @interface A { int value(); }

    static final int P = 1;

    static Object casts(Object x) {
        final int P = 9;
        Object u = (@A(P) Object) x;
        boolean b = x instanceof @A(P) String;
        @A(P) Object y = x;
        Runnable r = () -> { final int Q = 3; @A(Q) Object z = (@A(P) Object) x; };
        return y;
    }

    static Object creations() {
        final int P = 9;
        Object v = new @A(P) Object();
        Object w = new @A(P) int @A(P) [2];
        Supplier<Object> s = @A(P) Object::new;
        return s.get();
    }

    static Object anonymous() {
        final int P = 9;
        return new @A(P) Object() { Object q = (@A(P) Object) null; };
    }

    public static void main(String[] args) {
        System.out.println(casts("x"));
        System.out.println(creations() != null);
        AnnotatedElement superclass = anonymous().getClass().getAnnotatedSuperclass();
        System.out.println(superclass.getAnnotation(A.class).value());
    }
}
