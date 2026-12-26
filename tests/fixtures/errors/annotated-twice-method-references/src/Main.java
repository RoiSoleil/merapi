import java.lang.annotation.ElementType;
import java.lang.annotation.Retention;
import java.lang.annotation.RetentionPolicy;
import java.lang.annotation.Target;
import java.util.function.Supplier;

class Main {
    @Target(ElementType.TYPE_USE)
    @Retention(RetentionPolicy.RUNTIME)
    @interface A {
    }

    class In {
    }

    Supplier<Object> inner = @A Main.@A In::new;
    Object argument = f(@A Main.@A In::new, 1);
}
