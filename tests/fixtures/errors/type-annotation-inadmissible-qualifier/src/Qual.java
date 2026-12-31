import java.lang.annotation.ElementType;
import java.lang.annotation.Target;

class Qual {
    @Target(ElementType.TYPE_USE)
    @interface TA {}

    @Target(ElementType.TYPE_USE)
    @interface TB {}

    static class Top {
        static class Outer {
            static class SInner {}
        }
    }

    @TB Top.Outer.SInner a;
    @TA Top. @TB Outer b;
    @TA Top. @TB Outer.SInner c;
}
