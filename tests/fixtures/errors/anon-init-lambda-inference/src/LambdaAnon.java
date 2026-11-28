import java.io.IOException;

public class LambdaAnon {
    interface ThrowingRunnable<E extends Exception> {
        void run() throws E;
    }

    static <E extends Exception> void run(ThrowingRunnable<E> r) throws E {
        r.run();
    }

    static void io() throws IOException {
        run(() -> { Object o = new Object() {
            {
                if (Boolean.getBoolean("never")) {
                    throw new IOException("init");
                }
            }
        }; });
    }

    public static void main(String[] args) throws Exception {
        io();
        System.out.println("ok");
    }
}
