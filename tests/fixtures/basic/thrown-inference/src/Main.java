import java.io.IOException;
import java.util.concurrent.Callable;
public class Main {
    interface FailableConsumer<T, E extends Throwable> { void accept(T t) throws E; }
    interface FailableFunction<T, R, E extends Throwable> { R apply(T t) throws E; }
    interface FailableRunnable<E extends Throwable> { void run() throws E; }
    static <T, E extends Throwable> void accept(FailableConsumer<T, E> c, T v) throws E { c.accept(v); }
    static <T, R, E extends Throwable> R apply(FailableFunction<T, R, E> f, T v) throws E { return f.apply(v); }
    static <E extends Throwable> void run(FailableRunnable<E> r) throws E { r.run(); }
    static void io(String s) throws IOException { if (s == null) throw new IOException("x"); }
    static String id(String s) { return s; }
    static void none() { }
    static void wait1(Object o) throws InterruptedException { synchronized (o) { o.wait(1); } }
    public static void main(String[] args) throws Exception {
        accept(Thread::sleep, 1L);
        accept(x -> Thread.sleep(x), 1L);
        Object o = new Object();
        synchronized (o) { run(o::notify); }
        accept(Main::wait1, o);
        run(Main::none);
        run(() -> {});
        run(() -> { try { io(null); } catch (IOException e) { System.out.println("caught " + e.getMessage()); } });
        try { accept(Main::io, null); } catch (IOException e) { System.out.println("io " + e.getMessage()); }
        try { accept(s -> io(s), (String) null); } catch (IOException e) { System.out.println("io2 " + e.getMessage()); }
        System.out.println(apply(Main::id, "a") + apply(s -> s + "b", "a"));
        try { apply(s -> { io(s); return s; }, (String) null); } catch (IOException e) { System.out.println("io3"); }
        Callable<String> c = () -> apply(s -> s, "c");
        System.out.println(c.call());
        run(() -> { if (args.length > 5) throw new IOException(); });
        String r = apply(s -> { if (s.isEmpty()) throw new IllegalStateException(); return s; }, "z");
        System.out.println(r);
        noThrows();
        Rethrow.run();
        GenericRef.run();
    }
    static void noThrows() {
        run(() -> System.out.println("rt"));
        accept(System.out::println, "pr");
        try {
            run(() -> { throw new IllegalArgumentException("ok"); });
        } catch (IllegalArgumentException e) {
            System.out.println(e.getMessage());
        }
    }
}
