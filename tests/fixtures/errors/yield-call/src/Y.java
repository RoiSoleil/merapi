public class Y extends Thread {
    void spin(java.util.function.BooleanSupplier done) {
        while (!done.getAsBoolean()) yield();
        if (done.getAsBoolean()) Thread.yield();
    }

    static int yield(int x) {
        return x;
    }

    int use() {
        return yield(1) + Y.yield(2);
    }
}
