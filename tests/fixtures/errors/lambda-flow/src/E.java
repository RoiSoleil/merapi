import java.util.*;
import java.util.function.*;
public class E {

    void test(List<String> list) {
        int k = 0;
        k++;
        Runnable q = () -> System.out.println(k);
        int j = 0;
        Runnable q2 = () -> j++;
        int u;
        Runnable q3 = () -> System.out.println(u);
        Runnable thr = () -> { throw new Exception(); };
        java.util.concurrent.Callable<Object> ok = () -> { throw new Exception(); };
        Runnable unreachable = () -> { return; System.out.println(); };
        String s = "a";
        s = "b";
        list.forEach(x -> System.out.println(x + s));
        Supplier<Integer> si = () -> { while (true) { } };
        Runnable nested = () -> { int z = 1; z++; Runnable in = () -> System.out.println(z); };
    }
}
