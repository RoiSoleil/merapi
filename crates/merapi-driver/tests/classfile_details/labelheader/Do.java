package labelheader;

import java.util.function.IntSupplier;

public class Do {
    static int next(int n) {
        int s = 0;
        outer:
        for (int i = 0; i < 3; i++) {
            do {
                continue outer;
            } while (switch (n) { case 0 -> n > 1; default -> i > 2; });
            s++;
        }
        return s;
    }

    static int thrown(int n) {
        do {
            throw new IllegalStateException();
        } while (n > 1 && switch (n) { case 0: yield true; default: yield false; });
        return n;
    }

    static int lambda(int n) {
        IntSupplier s = () -> {
            do {
                if (n > 1) return 1;
                else return 2;
            } while (switch (n) { default -> true; });
            return 3;
        };
        return s.getAsInt();
    }

    static void empty(int n) {
        Runnable r = () -> {
            do {
                return;
            } while (switch (n) { default -> true; });
        };
        r.run();
    }
}
