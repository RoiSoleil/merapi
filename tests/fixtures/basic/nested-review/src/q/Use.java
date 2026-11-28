package q;

import java.util.function.*;
import p.Base;

public class Use {
    static String pick(Function<Integer, Object> f) { return "function " + f.apply(7); }
    static String pick(BiFunction<Integer, Integer, Object> f) { return "bifunction " + f.apply(1, 2); }

    interface Shape<L extends Use.Inner> { L make(); }
    class Inner { }

    int m() {
        int x = 1;
        Base b = new Base() {
            public String toString() { return "x=" + x; }
        };
        System.out.println(b);
        System.out.println(pick((Integer i) -> new Base(i) { }));
        Shape<Inner> s = () -> new Inner();
        return s.make() != null ? x : 0;
    }

    public static void main(String[] args) {
        System.out.println(new Use().m());
    }
}
