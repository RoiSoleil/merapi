package p;

import java.lang.annotation.ElementType;
import java.lang.annotation.Target;

@Target({ElementType.TYPE, ElementType.PACKAGE, ElementType.METHOD, ElementType.PARAMETER})
public @interface Mark {
}
