import java.lang.annotation.*;
@Retention(RetentionPolicy.CLASS) @Target({ElementType.TYPE_USE, ElementType.LOCAL_VARIABLE}) @interface DTA {}
@Retention(RetentionPolicy.RUNTIME) @Target(ElementType.TYPE_USE) @interface TA {}
class P {
    Object test(Object o) {
        Object a = (@TA String) o;
        Object b = new @TA String[2];
        boolean c = o instanceof @TA String;
        Object d = new @TA String("x");
        Object e = new String @TA [2] @TA [3];
        Object f = new String[2] @TA [] @TA [];
        return a;
    }
}
