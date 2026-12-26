import java.lang.annotation.ElementType;
import java.lang.annotation.Retention;
import java.lang.annotation.RetentionPolicy;
import java.lang.annotation.Target;
import java.util.List;
import java.util.Map;
import java.util.function.Function;
import java.util.function.IntFunction;
import java.util.function.Supplier;

class Main {
    @Target(ElementType.TYPE_USE)
    @Retention(RetentionPolicy.RUNTIME)
    @interface A {
        int value() default 0;
    }

    class In {
    }

    static class G<X> {
    }

    static Supplier<Object> created = @A java.lang.String::new;
    static Function<String, Integer> method = @A java.lang.String::length;
    static Supplier<Object> generic = @A java.util.ArrayList<@A(1) String>::new;
    static Function<List<String>, Integer> size = @A(2) java.util.List<@A String>::size;
    static IntFunction<Object> array = @A java.lang.String[]::new;
    static Function<Map.Entry<String, String>, Object> key = @A java.util.Map.Entry<String, String>::getKey;
    static Supplier<Object> nested = @A Main.G<@A(3) String>::new;
    Supplier<Object> inner = @A Main.In::new;

    public static void main(String[] args) {
        System.out.println(created.get() + "" + method.apply("abc") + generic.get() + size.apply(List.of("a"))
                + ((Object[]) array.apply(2)).length + key.apply(Map.entry("k", "v")));
        System.out.println(nested.get() != null && new Main().inner.get() instanceof In);
    }
}
