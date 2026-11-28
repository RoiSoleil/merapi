import java.io.IOException;
import java.util.function.Consumer;
public class M {
    static void io(String s) throws IOException { }
    static <T> void each(Consumer<T> c, T t) { }
    static <T> T read() throws IOException { return null; }
    interface Sup<R> { R get(); }
    static <R> R call(Sup<R> s) { return s.get(); }
    void m() {
        each(M::io, "x");
        String s = call(M::read);
        Consumer<String> c = M::io;
    }
}
