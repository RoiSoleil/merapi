package hidden;

import java.lang.annotation.*;

@Documented
@Retention(RetentionPolicy.RUNTIME)
public @interface Doc {
    Class<?> value() default Object.class;
}
