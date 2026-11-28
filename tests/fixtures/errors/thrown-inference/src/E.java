import java.io.IOException;
public class E {
    interface FailableRunnable<E extends Throwable> { void run() throws E; }
    interface IoRunnable<E extends IOException> { void run() throws E; }
    static <E extends Throwable> void run(FailableRunnable<E> r) throws E { r.run(); }
    static <E extends IOException> void io(IoRunnable<E> r) throws E { r.run(); }
    static void sleepy() throws InterruptedException { }
    void m() {
        run(() -> { throw new IOException(); });
        run(E::sleepy);
        io(E::sleepy);
        io(() -> Thread.sleep(1));
    }
}
