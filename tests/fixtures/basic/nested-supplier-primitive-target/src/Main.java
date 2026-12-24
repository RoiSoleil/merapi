import java.util.function.Function;
import java.util.function.Predicate;
import java.util.function.Supplier;

public class Main {
    static float f = 1.5f;
    static int i = 3;
    static char c = 'c';

    static <T> T of(Supplier<T> x) {
        return x.get();
    }

    static <T> T id(T t) {
        return t;
    }

    static <T> T ap(Function<Integer, T> f) {
        return f.apply(1);
    }

    static String wide(double x) {
        return "double " + x;
    }

    static String whole(long x) {
        return "long " + x;
    }

    static String either(Predicate<String> x) {
        return "predicate";
    }

    static String either(double x) {
        return "either " + x;
    }

    static String either(Object x) {
        return "object " + x;
    }

    public static void main(String[] args) {
        boolean b = args.length == 0;
        System.out.println(wide(of(() -> of(() -> f))));
        System.out.println(wide(of(() -> of(() -> of(() -> i)))));
        System.out.println(whole(of(() -> id(of(() -> c)))));
        System.out.println(whole(of(() -> { return of(() -> i); })));
        System.out.println(wide(of(() -> b ? of(() -> f) : of(() -> f))));
        System.out.println(wide(of(() -> switch (i) { case 3 -> of(() -> i); default -> i; })));
        System.out.println(either(of(() -> of(() -> f))));
        System.out.println(whole(of(() -> ap(x -> x))));
        double d = of(() -> of(() -> f));
        long l = of(() -> of(() -> c));
        System.out.println(d + " " + l);
    }
}
