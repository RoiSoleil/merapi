import java.util.function.Supplier;

public class Main {
    private final String constant = "constant";
    private String field = "field";

    class Base {
        Base(Supplier<String> s) {
            System.out.println(s.get());
        }
    }

    class Simple extends Base {
        Simple() {
            super(() -> constant);
        }
    }

    class Qualified extends Base {
        Qualified() {
            super(() -> Main.this.constant + constant + field);
        }
    }

    class Nested extends Base {
        Nested(int i) {
            super(() -> ((Supplier<String>) () -> constant + i).get());
        }
    }

    class Late extends Base {
        Late() {
            super(() -> "late");
            Supplier<String> s = () -> constant + field;
            System.out.println(s.get());
        }
    }

    public static void main(String[] args) {
        Main m = new Main();
        m.new Simple();
        m.new Qualified();
        m.new Nested(3);
        m.new Late();
    }
}
