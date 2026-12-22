import java.util.List;
import java.util.Set;

public class Main {
    static <R, C> void run(Visitor<R, C> v, C c) {
        System.out.println(v.visit(1));
        System.out.println(v.visit(c, "s"));
        System.out.println(v.visit("s", c));
        System.out.println(v.visit(List.of("a"), "a"));
        System.out.println(v.visit(1.5, 2.5, c));
        System.out.println(v.visit((Iterable<R>) null));
        System.out.println(v.visit(c, 1, 2));
        System.out.println(v.visit((Thread) null));
    }
    public static void main(String[] args) {
        run(new Strings(), 1);
        run(new Strings() {
            @Override
            public String visit(Thread a) {
                return "thread";
            }
        }, 2);
        run(new Adapter<CharSequence, Long>() {
            @Override
            public String visit(Long c, String s) {
                return "covariant";
            }
            @Override
            public String visit(Iterable<CharSequence> a) {
                return "sequences";
            }
        }, 3L);
        Adapter<String, Integer> a = new Strings();
        a.local(1);
    }
}
