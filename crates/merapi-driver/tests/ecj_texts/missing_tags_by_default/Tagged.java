import java.util.*; import java.io.*;
/** doc
 * @param <A> a */
public class Tagged<A, B> implements Comparable<Tagged<A, B>> {
 /** none */ public int a(int x, String... y) throws IOException, RuntimeException { return 1; }
 /** @param x d */ public int b(int x, int y) { return 1; }
 /** @return d
  * @throws IOException d */ public List<String> c(final int[] x) throws IOException, FileNotFoundException { return null; }
 /** none */ public List<String> d() { return null; }
 /** none */ public int[] e() { return null; }
 /** none */ public int f()[] { return null; }
 /** none */ public Map.Entry<String, int[]>[] g() { return null; }
 /** none */ public <T, U extends Exception> T h(T t) throws U { return null; }
 /** @param <T> d
  * @param t d
  * @throws U d */ public <T, U extends Exception> void i(T t) throws U, java.io.IOException { }
 /** {@inheritDoc} */ public int compareTo(Tagged<A, B> o) { return 0; }
 /** none */ public String toString() { return ""; }
 /** none */ @Override public int hashCode() { return 1; }
 /** @see Object#equals(Object) */ public boolean equals(Object o) { return true; }
 /** none */ public Tagged(int x) { } /** none */ protected Tagged(long x) { } /** none */ Tagged(char x) { } /** none */ private Tagged(byte x) { }
 /** @throws IOException d
  * @param x late */ public void j(int x) throws IOException { }
 /** @param */ public void k(int x) { }
 /** @param x*/ public void l(int x) { }
 /** @param x */ public void m(int x) { }
 /** @param  y d
  * @param x
  *   d */ public void n(int x) { }
 /** {@inheritDoc} */ public void o(int x) { }
 /** {@return the value} */ public int p() { return 1; }
 /** text @param x */ public void q(int x) { }
 /** @exception java.io.IOException d */ public void r() throws IOException { }
 /** {@code
  * @param x} */ public void s(int x) { }
 public void t(int x) { } /* @param */ public void u(int x) { }
 /** none */ public static class N<Z> { /** none */ public N(int q) { } /** none */ void v(int x) { } } /** none */ static class P<Z> { /** none */ public int w(int x) { return 1; } }
 /** none */ public record R(int x, int y) { /** none */ public R { } /** none */ public R(int z) { this(z, 1); } /** none */ public int x() { return x; } } /** @param x d */ record S(int x, int y) { }
 /** none */ public interface I<Q> { /** none */ int m(int x); /** none */ default void d(int y) { } } /** none */ public @interface An { /** none */ int v(); } /** none */ public enum E { /** none */ A; /** none */ E() { } /** none */ public int z(int y) { return 1; } }
 void loc() { /** none */ class L<Z> { /** none */ public int m(int x) { return 1; } } new Object() { /** none */ public int m(int x) { return 1; } }; }
 /** none */ public void rcv(Tagged<A, B> this, @Deprecated final int x) { } /** none */ public native int nat(int x); /** none */ public void unn(Object $a, int é) { } /** @param é d */ public void acc(int é) { }
}
/** none */ class TaggedToo extends Tagged<String, String> { /** none */ public int a(int x, String... y) { return 1; } /** @see Tagged#Tagged(int) */ public TaggedToo(int x) { super(x); } /** {@link Tagged#b(int, int)} */ public int b(int x, int y) { return 2; } /** {@link #b} */ public int[] e() { return null; } /** @see #d() */ public List<String> d() { return null; } }
/** none */ sealed class TaggedSealed<T> permits TaggedFinal { } /** none */ final class TaggedFinal extends TaggedSealed<String> { }
