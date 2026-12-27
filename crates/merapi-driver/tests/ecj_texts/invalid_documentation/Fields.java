import java.util.List;
public record Fields(int a) {
    /** {@value #L} */ public static final int A = 1;
    /** {@link #L} */ public static final int B = 1;
    /** {@link En#Y} */ static final List<String> L = null;
    /** {@link En#Y} */ static final int M = 1;
    /** {@link #Y} {@link Nope} */ static final List<String> N = null;
    /** {@link #L} {@link En#Y} */ public void m() { }
    /** x */ public enum En { /** {@link #W} {@link #Y} */ X, /** {@link En#Y} */ W; }
}
class Jj { /** {@link #L} {@link En#Y} {@link #Z} */ public static final int A = 1; /** {@link En#Y} {@link Nope} */ static List<String> L; enum En { X } }
/** x */ class Jk { /** {@link Jl#Y} {@link Jl#Z} */ public int a; /** {@link Jl#Y} */ static int b; }
/** x */ class Jl { }
class Jn<T extends Exception> { /** @throws T a @throws U b @exception V c */ public <U extends RuntimeException, V> void a() throws T { } /** @throws U b @throws T a */ public <U extends Exception> void b() throws U { } }
class Jo { static <T> T g(java.util.List<T> l, Class<T> c) { return null; } /** {@link Jq#g(Object, Class)} {@link Jq#h(Object)} {@link Jq#i(Number)} */ public void m() { } }
class Jq { @Deprecated static <T> T g(T l, Class<T> c) { return null; } @Deprecated <T> void h(T t) { } @Deprecated <T extends Number> void i(T t) { } }
