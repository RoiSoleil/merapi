import java.util.*;
import java.util.function.*;

public class L {
    int base = 10;
    class Inner {
        int v;
        Inner(int v) { this.v = v; }
        Inner() { this(0); }
        IntSupplier sum() { return () -> v + base; }
    }
    static class Box {
        final String s;
        Box(String s) { this.s = s; }
    }

    List<Integer> run(int k) {
        int local = k * 2;
        Runnable r = new Runnable() {
            public void run() {
                Supplier<String> s = () -> "anon " + local + base;
                System.out.println(s.get());
            }
        };
        r.run();
        class Loc {
            int f(int x) {
                Function<Integer, Integer> g = y -> y + x + local + base;
                return g.apply(1);
            }
        }
        System.out.println(new Loc().f(2));
        Supplier<Loc> mk = Loc::new;
        System.out.println(mk.get().f(3));
        IntFunction<Inner> ctor = Inner::new;
        Supplier<Inner> ctor0 = Inner::new;
        System.out.println(ctor.apply(5).sum().getAsInt() + " " + ctor0.get().v);
        Function<String, Box> bx = Box::new;
        System.out.println(bx.apply("b").s);
        Supplier<Object> anonSup = () -> new Object() { public String toString() { return "inside " + local; } };
        System.out.println(anonSup.get());
        System.out.println(Optional.of(7).map(x -> new Object() { public String toString() { return "mapped " + x + local; } }).get());
        List<Integer> out = new ArrayList<>();
        Comparator<Integer> cmp = new Comparator<Integer>() {
            public int compare(Integer a, Integer b) {
                BiFunction<Integer, Integer, Integer> d = (p, q) -> q - p + local - local;
                return d.apply(a, b);
            }
        };
        out.add(3); out.add(1); out.add(2);
        out.sort(cmp);
        return out;
    }

    public static void main(String[] args) {
        System.out.println(new L().run(4));
    }
}
