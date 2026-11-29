public class Y extends Thread {
    void spin(java.util.function.BooleanSupplier done) {
        while (!done.getAsBoolean()) yield();
        if (done.getAsBoolean()) Thread.yield();
    }

    static int yield(int x) {
        return x;
    }

    int use() {
        yield(3);
        yield(1 + 2);
        return yield(1) + Y.yield(2);
    }
}
