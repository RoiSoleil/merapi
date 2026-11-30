import java.util.function.Supplier;

public class Main {
    private int secret = 7;

    private static String hidden() {
        return "hidden";
    }

    class Inner {
        int peek() {
            Supplier<Integer> s = () -> secret + 1;
            return s.get();
        }
    }

    static class Nested {
        String call() {
            Runnable r = () -> System.out.println(hidden());
            r.run();
            return hidden();
        }
    }

    public static void main(String[] args) {
        Main m = new Main();
        System.out.println(m.new Inner().peek());
        System.out.println(new Nested().call());
        Supplier<String> s = () -> "main " + m.secret;
        System.out.println(s.get());
    }
}
