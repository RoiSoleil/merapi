import java.lang.annotation.ElementType;
import java.lang.annotation.Repeatable;
import java.lang.annotation.Retention;
import java.lang.annotation.RetentionPolicy;
import java.lang.annotation.Target;
import java.util.Arrays;

public class Main {
    @Retention(RetentionPolicy.RUNTIME)
    @Target({ElementType.TYPE_USE, ElementType.PARAMETER})
    @Repeatable(As.class)
    @interface A {
        int value();
    }

    @Retention(RetentionPolicy.RUNTIME)
    @Target({ElementType.TYPE_USE, ElementType.PARAMETER})
    @interface As {
        A[] value();
    }

    @Retention(RetentionPolicy.RUNTIME)
    @Target(ElementType.TYPE_USE)
    @interface B {
    }

    void one(@A(1) @B Main this) {
    }

    void two(@A(1) @A(2) Main this, @A(3) String s) {
    }

    public static void main(String[] args) throws Exception {
        System.out.println(Arrays.toString(Main.class.getDeclaredMethod("one").getAnnotatedReceiverType().getAnnotations()));
        System.out.println(Arrays.toString(Main.class.getDeclaredMethod("two", String.class).getAnnotatedReceiverType().getAnnotations()));
    }
}
