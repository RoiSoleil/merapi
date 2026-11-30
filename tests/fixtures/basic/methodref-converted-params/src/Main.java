import java.util.Arrays;
import java.util.List;
import java.util.function.BiFunction;
import java.util.function.Function;

public class Main {
    interface Tri<A, B, C, R> {
        R apply(A a, B b, C c);
    }

    public static void main(String[] args) {
        BiFunction<String, Object, String> formatted = String::formatted;
        System.out.println(formatted.apply("<%s>", "x"));
        BiFunction<String, Integer, String> format = String::format;
        System.out.println(format.apply("%d!", 4));
        Tri<String, Integer, Long, String> three = String::format;
        System.out.println(three.apply("%d %d", 1, 2L));
        BiFunction<Integer, Integer, List<Integer>> list = Arrays::asList;
        System.out.println(list.apply(1, 2));
        Function<CharSequence, Integer> length = CharSequence::length;
        System.out.println(length.apply("abc"));
        Function<Object, String> str = Object::toString;
        System.out.println(str.apply(5));
    }
}
