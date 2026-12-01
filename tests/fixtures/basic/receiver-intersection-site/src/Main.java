import java.util.function.Supplier;

public class Main {
    static String use(boolean flag) {
        var x = flag ? new p.A() : new p.B();
        Supplier<String> s = x::hi;
        return x.hi() + s.get();
    }

    public static void main(String[] args) {
        if (args.length > 0) {
            System.out.println(use(args.length > 1));
        }
        p.A[] arr = {new p.A()};
        System.out.println(arr.length + " " + arr.clone().length + " " + new p.A().name);
    }
}
