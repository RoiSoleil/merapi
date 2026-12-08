import java.util.function.IntSupplier;
import java.util.function.Supplier;

enum E {
    A;

    static int s = 1;
    static final int K = 2;

    Supplier<Integer> field = () -> s;

    E() {
        Supplier<Integer> f = () -> s;
        Runnable r = () -> System.out.println(s);
        IntSupplier g = () -> K;
        Object o = new Object() {
            int x = s;
        };
        Runnable nested = () -> {
            Runnable inner = () -> System.out.println(s);
        };
    }

    {
        Runnable q = () -> {
            int y = s;
        };
    }

    void m() {
        Runnable ok = () -> System.out.println(s);
    }

    static {
        Runnable ok = () -> System.out.println(s);
    }
}
