import java.lang.annotation.*;
@Retention(RetentionPolicy.RUNTIME) @Target(ElementType.TYPE_USE) @interface TA {}
class P {
    static <T> T id(T t) { return t; }
    Object test() {
        String a = P.<@TA String>id("x");
        Object b = new <@TA String> java.util.ArrayList<String>();
        Object c = this.<@TA String>id("y");
        return a;
    }
    <T> T id2(T t) { return t; }
}
