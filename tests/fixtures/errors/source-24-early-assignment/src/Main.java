public class Main {
    Runnable r;
    int x;

    public Main() {
        this(r = () -> {});
    }

    public Main(int a) {
        this(x = a, 0);
    }

    public Main(Runnable r) {}

    public Main(int a, int b) {}
}
