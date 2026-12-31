import java.lang.annotation.ElementType;
import java.lang.annotation.Target;

class Mixed {
    @Target(ElementType.TYPE_USE)
    @interface TA {}

    @Target(ElementType.TYPE_USE)
    @interface TA2 {}

    @Target({ElementType.TYPE_USE, ElementType.FIELD})
    @interface DTA {}

    @Target(ElementType.FIELD)
    @interface DA {}

    @Target(ElementType.FIELD)
    @interface DA2 {}

    @DTA @DA @TA @DA2 @TA2 java.lang.Object f4;
}
