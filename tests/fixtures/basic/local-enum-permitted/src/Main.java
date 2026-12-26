public class Main {
    static class B {
        static void g() {
            enum X implements J { P }
            System.out.println(X.P + " " + f(X.P));
        }
    }

    sealed interface J { }

    record Y() implements J { }

    static int f(J j) {
        return switch (j) {
            case Y y -> 1;
            default -> 2;
        };
    }

    Runnable r = () -> {
        enum Z implements J { R { public String toString() { return "r"; } } }
        System.out.println(Z.R);
    };

    public static void main(String[] args) {
        enum X implements K { P, Q { } }
        B.g();
        new Main().r.run();
        System.out.println(X.valueOf("Q") + " " + f(new Y()));
    }
}

sealed interface K { }
