import java.util.function.IntSupplier;

public class Gd {
    static int f(Object o, int k) {
        IntSupplier s = () -> {
            int n = 0;
            n++;
            switch (o) {
                case Integer i when i > n -> { return 1; }
                default -> { return 0; }
            }
        };
        int m = 0;
        m++;
        int r = switch (k) {
            case 1 -> {
                switch (o) {
                    case String t when t.length() > m: yield 2;
                    default: yield 3;
                }
            }
            default -> 4;
        };
        return s.getAsInt() + r;
    }
}
