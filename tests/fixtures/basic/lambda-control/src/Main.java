import java.util.*;
import java.util.function.*;

interface Greeter {
    String name();
    default Supplier<String> greeting() { return () -> "hello " + name(); }
    static Function<String, Greeter> of() { return n -> () -> n; }
}

public class Main implements Greeter {
    int base = 100;

    public String name() { return "main"; }

    <T> List<T> twice(T t) { return List.of(t, t); }

    static int sum(int... xs) { int s = 0; for (int x : xs) s += x; return s; }

    Function<Integer, Integer> adder() {
        return x -> {
            int acc = 0;
            for (int i = 0; i < x; i++) {
                if (i % 2 == 0) continue;
                acc += i + base;
            }
            return acc;
        };
    }

    static String classify(int n) {
        IntFunction<String> f = v -> {
            switch (v) {
                case 0: return "zero";
                case 1: return "one";
                default:
                    try {
                        if (v < 0) throw new IllegalArgumentException("neg");
                        return "many";
                    } catch (IllegalArgumentException e) {
                        return e.getMessage();
                    } finally {
                        System.out.print("");
                    }
            }
        };
        return f.apply(n);
    }

    public static void main(String[] args) {
        Main m = new Main();
        System.out.println(m.greeting().get());
        System.out.println(Greeter.of().apply("anon").name());
        Function<String, List<String>> tw = m::<String>twice;
        System.out.println(tw.apply("t"));
        IntBinaryOperator s2 = Main::sum;
        System.out.println(s2.applyAsInt(4, 5));
        Supplier<Integer> s0 = Main::sum;
        System.out.println(s0.get());
        System.out.println(m.adder().apply(6));
        System.out.println(classify(0) + classify(1) + classify(5) + classify(-1));
        Supplier<Integer> boxed = () -> 1;
        IntSupplier unboxed = () -> Integer.valueOf(2);
        LongSupplier widened = () -> 3;
        DoubleUnaryOperator half = d -> d / 2;
        System.out.println(boxed.get() + unboxed.getAsInt() + widened.getAsLong() + half.applyAsDouble(9));
        BiFunction<Integer, Integer, Integer> pick = (a, b) -> a > b ? a : b;
        System.out.println(pick.apply(3, 8));
        Function<Integer, Function<Integer, Function<Integer, Integer>>> curry = a -> b -> c -> a * 100 + b * 10 + c;
        System.out.println(curry.apply(1).apply(2).apply(3));
        List<Runnable> rs = new ArrayList<>();
        for (String w : List.of("x", "y")) rs.add(() -> System.out.print(w));
        rs.forEach(Runnable::run);
        System.out.println();
        outer:
        for (int i = 0; i < 3; i++) {
            Runnable r = () -> {
                inner:
                for (int j = 0; j < 3; j++) {
                    if (j == 1) break inner;
                    System.out.print(j);
                }
            };
            r.run();
            if (i == 1) break outer;
        }
        System.out.println();
        Object o = (Runnable) () -> {};
        System.out.println(o instanceof Runnable);
        Predicate<Object> isStr = String.class::isInstance;
        System.out.println(isStr.test("s") + " " + isStr.test(1));
        Function<Object, String> ts = Object::toString;
        System.out.println(ts.apply(42));
        int[] counter = {0};
        Runnable inc = () -> counter[0]++;
        inc.run();
        inc.run();
        System.out.println(counter[0]);
        Supplier<Supplier<String>> ss = () -> m::name;
        System.out.println(ss.get().get());
        Consumer<String> c1 = s -> System.out.print(s.length());
        c1.andThen(s -> System.out.println("|" + s)).accept("abc");
    }
}
