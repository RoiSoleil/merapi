import java.util.function.*;

public class Main {
    int f = 3;
    Runnable r0 = () -> System.out.println("field " + f);
    static Supplier<String> s0 = () -> "static";



    static int run(IntOp op, int a, int b) { return op.apply(a, b); }

    void inst() {
        Runnable q = () -> System.out.println("inst " + f);
        q.run();
    }

    public static void main(String[] args) {
        int x = 10;
        Function<Integer, Supplier<Integer>> g = a -> () -> a + x;
        System.out.println(g.apply(2).get());
        Runnable r = () -> System.out.println("hi");
        r.run();
        IntOp add = (a, b) -> a + b;
        System.out.println(add.apply(3, 4));
        System.out.println(run((int a, int b) -> a * b, 6, 7));
        System.out.println(run((a, b) -> { if (a > b) return a - b; return b - a; }, 3, 9));
        Predicate<String> empty = s -> s.isEmpty();
        System.out.println(empty.test("") + " " + empty.test("x"));
        BiFunction<String, Integer, String> rep = (s, n) -> s.repeat(n);
        System.out.println(rep.apply("ab", 3));
        new Main().inst();
        new Main().r0.run();
        System.out.println(s0.get());
        Supplier<Runnable> sr = () -> () -> System.out.println("nested " + x);
        sr.get().run();
    }
}
