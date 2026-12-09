import java.lang.annotation.ElementType;
import java.lang.annotation.Retention;
import java.lang.annotation.RetentionPolicy;
import java.lang.annotation.Target;

@Retention(RetentionPolicy.CLASS)
@Target({ElementType.TYPE_USE, ElementType.LOCAL_VARIABLE})
@interface DTA {
}

@Retention(RetentionPolicy.RUNTIME)
@Target(ElementType.TYPE_USE)
@interface TA {
}

class P {
    int test(Object o) {
        if (o instanceof @DTA String s) {
            return s.length();
        }
        if (o instanceof @TA String t) {
            return t.length();
        }
        @DTA String u = String.valueOf(o);
        @TA String v = String.valueOf(o);
        return u.length() + v.length();
    }
}
