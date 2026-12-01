package hidden;

import java.lang.annotation.*;

@Documented
public @interface Multi {
    En e() default En.X;

    String s() default Constants.C;

    Doc d() default @Doc(Secret.class);
}
