import java.io.IOException;

public class GenericRef {
    interface FailableSupplier<R, E extends Throwable> { R get() throws E; }
    static <R, E extends Throwable> R call(FailableSupplier<R, E> s) throws E { return s.get(); }
    static <T> T read() throws IOException { throw new IOException("r"); }
    static <T> T none() { return null; }
    interface Th<X extends Exception> { void run() throws X; }
    static <X extends Exception> void run(Th<X> t) throws X { t.run(); }
    static <E extends IOException> void voidThrows() throws E { }
    static class GCtor {
        final String tag;
        <X extends Exception> GCtor() throws X { tag = "ctor"; }
    }

    static void run() {
        try {
            String s = call(GenericRef::read);
            System.out.println(s);
        } catch (IOException e) {
            System.out.println("io " + e.getMessage());
        }
        String n = call(GenericRef::none);
        System.out.println(n);
        try {
            run(GenericRef::voidThrows);
            System.out.println("void ref");
        } catch (IOException e) {
            System.out.println("unexpected");
        }
        GCtor g = call(GCtor::new);
        System.out.println(g.tag);
    }
}
