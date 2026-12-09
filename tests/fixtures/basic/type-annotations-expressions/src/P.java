import java.lang.annotation.*;
@Retention(RetentionPolicy.CLASS) @Target({ElementType.TYPE_USE, ElementType.LOCAL_VARIABLE}) @interface DTA {}
@Retention(RetentionPolicy.RUNTIME) @Target(ElementType.TYPE_USE) @interface TA {}
class P {
    Object test(Object o) {
        Object a = (@TA String) o;
        Object b = new @TA String[2];
        boolean c = o instanceof @TA String;
        Object d = new @TA String("x");
        return a;
    }
}
