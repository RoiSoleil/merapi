public class Main {
    private final Object lock = new Object();
    private int count;

    void increment() {
        synchronized (lock) {
            count++;
        }
    }

    int get() {
        synchronized (this) {
            return count;
        }
    }

    static int classLock(int[] values) {
        int sum = 0;
        synchronized (Main.class) {
            for (int v : values) {
                if (v < 0) {
                    break;
                }
                sum += v;
            }
        }
        return sum;
    }

    static String throwInside(Object o) {
        try {
            synchronized (o) {
                if (o.hashCode() != 0) {
                    throw new IllegalStateException("inside");
                }
                return "unreached";
            }
        } catch (IllegalStateException e) {
            return "released " + Thread.holdsLock(o);
        }
    }

    static void empty(Object o) {
        synchronized (o) {
        }
    }

    public static void main(String[] args) throws Exception {
        Main m = new Main();
        Thread[] threads = new Thread[4];
        for (int t = 0; t < threads.length; t++) {
            threads[t] = new Thread(new Runner(m));
            threads[t].start();
        }
        for (Thread t : threads) {
            t.join();
        }
        System.out.println(m.get());
        System.out.println(classLock(new int[] {1, 2, 3, -1, 5}));
        System.out.println(throwInside(new Object()));
        empty("x");
        try {
            empty(null);
        } catch (NullPointerException e) {
            System.out.println("npe");
        }
        System.out.println(Thread.holdsLock(m));
    }
}

class Runner implements Runnable {
    private final Main main;

    Runner(Main main) {
        this.main = main;
    }

    public void run() {
        for (int i = 0; i < 1000; i++) {
            main.increment();
        }
    }
}
