import java.io.*; import java.util.*; import java.util.function.*;
class A { String z() { return "zA"; } } class B extends A { String b() { return "b"; } } class D extends B implements Comparable<D> { public int compareTo(D d) { return 0; } } class E1 extends Exception { } class E2 extends E1 { }
interface Callable2 { Object c() throws Exception; }
interface Aa<T> { B cur(); T v(int a); }
interface Pq extends Aa<B> { }
interface Xx extends Pq, Aa<B> { default B cur() { return null; } B g(B a); B v(int a); }
interface Mm<T> { B cur(); T g(B a); }
interface Zz { B cur(); B g(B a); }
abstract class Kc implements Mm<B>, Zz { public B cur() { return null; } }
abstract class Ab extends Kc implements Zz, Mm<B> { Object in() throws Exception { return ((Supplier<Object>) this::cur).get(); } }
final class Im extends Ab implements Aa<B>, Pq, Xx, Mm<B>, Zz { public D cur() { return new D(); } public D g(B a) { return new D(); } public D v(int a) { return new D(); } public D v(int... a) { return new D(); } public String toString() { return "Im"; } }
class M { static String w(Object o) { return "O"; } static String w(A o) { return "A"; } static String w(B o) { return "B"; } static String w(D o) { return "D"; } static boolean p() { return true; } static <T> T id(T t) { return t; }
 static <X extends Mm<B> & Aa<B>> Object c0(X x, List<X> l) throws Exception { return M.w(p() ? x.cur() : null); }
 static <X extends Mm<B> & Aa<B>> Object c1(X x, List<X> l) throws Exception { Supplier<Object> s = x::cur; return s.get(); }
 static <X extends Mm<B> & Aa<B>> Object c2(X x, List<X> l) throws E1 { Supplier<Object> s = x::cur; return s.get(); }
 public static String run() { StringBuilder s = new StringBuilder(); Im x = new Im(); try { s.append(c0(x, List.of(x))); } catch (Throwable t) { s.append(t.getClass().getName()); } try { s.append(c1(x, List.of(x))); } catch (Throwable t) { s.append(t.getClass().getName()); } try { s.append(c2(x, List.of(x))); } catch (Throwable t) { s.append(t.getClass().getName()); } try { s.append(x.in()); } catch (Throwable t) { s.append(t.getClass().getName()); } for (Class<?> k : new Class<?>[] { Im.class, Ab.class, Kc.class }) { var ms = new TreeSet<String>(); for (var m : k.getDeclaredMethods()) ms.add(m.toString()); s.append(ms); } return s.toString().replaceAll("@[0-9a-f]+", ""); } }
