import java.io.IOException;

public class GenericRef {
    interface FailableSupplier<R, E extends Throwable> { R get() throws E; }
    static <R, E extends Throwable> R call(FailableSupplier<R, E> s) throws E { return s.get(); }
    static <T> T read() throws IOException { throw new IOException("r"); }
    static <T> T none() { return null; }

    static void run() {
        try {
            String s = call(GenericRef::read);
            System.out.println(s);
        } catch (IOException e) {
            System.out.println("io " + e.getMessage());
        }
        String n = call(GenericRef::none);
        System.out.println(n);
    }
}
