import java.lang.annotation.*;
class P {
    @Target(ElementType.TYPE_USE) @interface A {}
    record R(Object o) {}
    void m(Object o) {
        if (o instanceof @A R(@A Object x)) {}
        if (o instanceof R(@A String s)) {}
        if (o instanceof @A String s) {}
        java.util.List<@A String> l = null;
        switch (o) { case @A R(var y) -> {} default -> {} }
    }
}
