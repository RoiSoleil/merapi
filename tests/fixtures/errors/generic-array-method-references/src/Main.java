import java.lang.annotation.ElementType;
import java.lang.annotation.Retention;
import java.lang.annotation.RetentionPolicy;
import java.lang.annotation.Target;
import java.util.List;
import java.util.function.IntFunction;

class Main {
    @Target(ElementType.TYPE_USE)
    @Retention(RetentionPolicy.RUNTIME)
    @interface A {
    }

    static class G<X> {
        class Gi {
        }
    }

    IntFunction<Object> inner = G<String>.Gi[]::new;
    IntFunction<Object> annotated = @A G<String>.Gi[]::new;
    IntFunction<Object> list = java.util.List<String>[][]::new;
    IntFunction<Object> wildcard = List<?>[]::new;
    IntFunction<Object> raw = List[]::new;

    <T> Object variable() {
        return same(T[]::new);
    }

    static Object same(IntFunction<Object> function) {
        return function;
    }
}
