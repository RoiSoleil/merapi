import java.lang.annotation.ElementType;
import java.lang.annotation.Target;

class M {
    @Target(ElementType.TYPE_USE) @interface TA {}
    @interface DA {}
    record R(Object o) {}
    void m(Object o) {
        if (o instanceof final String) {}
        if (o instanceof static String s) {}
        if (o instanceof final R(var x)) {}
        if (o instanceof @DA R(var x)) {}
        if (o instanceof @TA R(var x)) {}
        if (o instanceof R(@DA R(var y))) {}
        switch (o) {
            case final R(var z) -> {}
            case @DA R(var z) when z == null -> {}
            default -> {}
        }
        if (o instanceof (R(var w))) {}
        if (o instanceof R((var v))) {}
    }
}
