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

    class Inner {
        int m() {
            return 7;
        }
    }

    static <T> T same(T t) {
        return t;
    }

    static Function<String, Integer> method = java.lang.@A String::length;
    static IntFunction<Object[]> array = java.lang.@A String[]::new;
    static Supplier<Object> generic = java.util.@A ArrayList<String>::new;
    static Supplier<Object> raw = java.util.@A(3) ArrayList::new;
    static Function<Main.Inner, Integer> inner = Main.@A Inner::m;

    public static void main(String[] args) {
        Function<String, Integer> cast = (Function<String, Integer>) java.lang.@A String::length;
        Function<String, Integer> choice = args.length > 0 ? null : java.lang.@A String::hashCode;
        System.out.println(method.apply("abc") + " " + array.apply(2).length + " " + generic.get()
                + raw.get() + inner.apply(new Main().new Inner()) + cast.apply("ab") + choice.apply("")
                + Main.<Function<String, Integer>>same(java.lang.@A String::length).apply("abcd"));
    }
}
