public class Main {
    enum E {
        A, B {
            static final int A = 5;
            int read(Integer o) { return switch (o) { case A -> 1; default -> 3; }; }
        },
        D {
            static final String A = "x";
            int read(String o) { return switch (o) { case A -> 1; default -> 3; }; }
        };
        int read(Integer o) { return 0; }
        int read(String o) { return 0; }
    }

    public static void main(String[] args) {
        for (E e : E.values()) {
            System.out.println(e.read(5) + " " + e.read(6) + " " + e.read("x") + " " + e.read("y"));
        }
    }
}
