import java.util.function.IntSupplier;

public class Main {
    int size() {
        return 1;
    }

    record R(Object o) {
    }

    static int select(R r) {
        return switch (r) {
            case R(String s) -> 1;
            case R(Object o) -> 2;
        };
    }

    class Inner {
    }

    public static void main(String[] args) {
        Main m = null;
        try {
            IntSupplier s = m::size;
            System.out.println("created");
        } catch (NullPointerException e) {
            System.out.println(e.getMessage());
        }
        try {
            m.new Inner();
            System.out.println("created");
        } catch (NullPointerException e) {
            System.out.println(e.getMessage());
        }
        try {
            select(null);
            System.out.println("selected");
        } catch (NullPointerException e) {
            System.out.println(e.getMessage());
        }
    }
}
