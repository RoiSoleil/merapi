import java.util.Arrays;
import java.util.List;
import java.util.function.BiFunction;
import java.util.function.Function;
import java.util.function.Supplier;

public class Main {
    interface Tri<A, B, C, R> {
        R apply(A a, B b, C c);
    }

    interface CL<T> {
        Object m(T t);
    }

    static class Base {
        String v(Object... a) {
            return "v" + a.length;
        }
    }

    static class Sub extends Base implements Runnable, R {
        public void run() {
        }

        public String run2(Object... a) {
            return "run2 " + a.length;
        }
    }

    interface F {
        String m(Sub s);
    }

    interface R {
        String run2(Object... a);
    }

    interface I<T> {
        Object m(T[] t);
    }

    static <U extends Base & R, T extends U> String chained(T t) {
        Supplier<String> s = t::run2;
        Supplier<String> s2 = t::v;
        return s.get() + " " + s2.get();
    }

    static <T extends Base & Runnable> String bounded(T t) {
        BiFunction<T, Object, String> f = T::v;
        return f.apply(t, "y");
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
        BiFunction<Sub, Object, String> inherited = Sub::v;
        System.out.println(inherited.apply(new Sub(), "x"));
        Function<Sub, String> none = Sub::v;
        System.out.println(none.apply(new Sub()));
        CL<int[]> clone = int[]::clone;
        System.out.println(((int[]) clone.m(new int[] {1, 2})).length);
        System.out.println(bounded(new Sub()));
        F declared = Base::v;
        System.out.println(declared.m(new Sub()));
        I<String> strings = String[]::clone;
        System.out.println(((String[]) strings.m(new String[] {"a", "b"})).length);
        System.out.println(chained(new Sub()));
    }
}
