import java.lang.annotation.ElementType;
import java.lang.annotation.Target;
import java.util.function.Function;
import java.util.function.IntFunction;
import java.util.function.Supplier;

class Main {
    @Target(ElementType.TYPE_USE)
    @interface A {
        int value() default 0;
    }

    static class Generic<T> {
        class Inner {
        }
    }

    Function<String, Integer> method = java.lang.@A String::length;
    IntFunction<Object[]> array = java.lang.@A String[]::new;
    Supplier<Object> inner = Main.Generic<String>.@A Inner::new;
    Function<String, Integer> last = java.lang.@Nope String::length;
}
