import java.lang.annotation.ElementType;
import java.lang.annotation.Target;

class Pos {
    @Target(ElementType.TYPE_USE)
    @interface TA {}

    @Target(ElementType.TYPE_USE)
    @interface TC {}

    static class Outer {
        static class SInner {}
    }

    @TA Outer. @TC SInner field;
}
