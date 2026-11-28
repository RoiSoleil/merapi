package q;

import static p.Filter.Result.ALLOW;
import static p.Filter.Result.*;

import java.lang.reflect.Modifier;
import p.Filter;
import p.Filter.Nested.Pair;
import p.Filter.Result;

public class Main {
    static Result r = ALLOW;

    public static void main(String[] args) {
        Filter f = new Filter.Default();
        System.out.println(r + " " + BLOCK + " " + f.check(Main.class) + " " + f.check(null));
        Pair pair = new Pair(1, 2);
        System.out.println(pair + " " + Filter.Nested.NAME);
        Filter.Base b = new Filter.Base() {
            public int value() { return 42; }
        };
        System.out.println(b.value());
        for (Class<?> c : Filter.class.getDeclaredClasses()) {
            System.out.println(c.getName() + " " + Modifier.toString(c.getModifiers()));
        }
        System.out.println(Modifier.toString(Pair.class.getModifiers()));
    }
}
