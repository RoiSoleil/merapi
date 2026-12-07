import java.util.function.Supplier;

public class Main {
    static class A {}

    interface B {
        String m(String... args);
    }

    static class C extends A implements B {
        public String m(String... args) {
            return "m" + args.length;
        }
    }

    public static void main(String[] args) {
        var i = (A & B) new C();
        Supplier<String> s = i::m;
        System.out.println(s.get());
    }
}
