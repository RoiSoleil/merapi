import java.lang.annotation.ElementType;
import java.lang.annotation.Retention;
import java.lang.annotation.RetentionPolicy;
import java.lang.annotation.Target;

@Retention(RetentionPolicy.CLASS)
@Target({ElementType.TYPE_USE, ElementType.LOCAL_VARIABLE})
@interface DTA {
}

class P {
    int sw(Object o) {
        return switch (o) {
            case @DTA String s -> s.length();
            case Integer i -> i;
            default -> 0;
        };
    }
}
