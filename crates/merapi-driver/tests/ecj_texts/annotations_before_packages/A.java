import java.lang.annotation.ElementType;
import java.lang.annotation.Target;
import java.util.List;

class A {
    @Target(ElementType.TYPE_USE)
    @interface T {
    }

    Object cast(Object x) {
        return (@T java.lang.String) x;
    }

    Object array(Object x) {
        return (@T java.lang.String[]) x;
    }

    boolean test(Object x) {
        return x instanceof @T java.lang.String;
    }

    boolean pattern(Object x) {
        return x instanceof @T java.lang.String s && s != null;
    }

    Object created() {
        return new @T java.lang.Object();
    }

    Object createdArray() {
        return new @T java.lang.String[1];
    }

    List<@T java.lang.String> argument() {
        return null;
    }

    Object valid(Object x) {
        return (java.lang.@T String) x;
    }

    Object simple(Object x) {
        return (@T String) x;
    }
}
