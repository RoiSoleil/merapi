public class Main implements AutoCloseable {
    final Main inner = this;

    public void close() {}

    public static void main(String[] args) {
        Main m = new Main();
        try (m) {
            System.out.println("first");
        }
        try (m.inner) {
            System.out.println("second");
        }
        try (Main declared = new Main()) {
            System.out.println("third");
        }
    }
}
