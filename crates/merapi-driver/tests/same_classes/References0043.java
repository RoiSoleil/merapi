import java.io.*; import java.util.*; import java.util.function.*;
class A { String z() { return "zA"; } } class B extends A { String b() { return "b"; } } class D extends B implements Comparable<D> { public int compareTo(D d) { return 0; } } class E1 extends Exception { } class E2 extends E1 { }
interface Callable2 { Object c() throws Exception; }
interface Bz { default B cur() { return null; } B g(B a); }
interface Aa { B cur(); }
interface Zz<T> { T cur(); }
interface Mm<T> extends Bz, Aa { default B cur() { return null; } T g(T a); }
interface Ny { B cur(); }
abstract class Kc<T> implements Zz<B>, Bz { public abstract B cur(); }
abstract class Ab { public abstract B cur(); @Deprecated public abstract B g(B a); Object in() throws Exception { return M.w(cur()); } }
class Im extends Ab implements Bz, Aa, Zz<B>, Mm<B>, Ny { public D cur() { return new D(); } public D g(B a) { return new D(); } public D v(int a) { return new D(); } public D v(int... a) { return new D(); } public String toString() { return "Im"; } }
class M { static String w(Object o) { return "O"; } static String w(A o) { return "A"; } static String w(B o) { return "B"; } static String w(D o) { return "D"; } static boolean p() { return true; } static <T> T id(T t) { return t; }
 static <X extends Ab & Zz<B> & Mm<B> & Ny> Object c0(X x, List<X> l) throws Exception { return ((Callable2) () -> x.cur()).c(); }
 static <X extends Ab & Zz<B> & Mm<B> & Ny> Object c1(X x, List<X> l) throws Exception { Supplier<? extends A> s = x::cur; return s.get().z(); }
 static <X extends Ab & Zz<B> & Mm<B> & Ny> Object c2(X x, List<X> l) throws Exception { Callable2 s = x::cur; return s.c(); }
 public static String run() { StringBuilder s = new StringBuilder(); Im x = new Im(); try { s.append(c0(x, List.of(x))); } catch (Throwable t) { s.append(t.getClass().getName()); } try { s.append(c1(x, List.of(x))); } catch (Throwable t) { s.append(t.getClass().getName()); } try { s.append(c2(x, List.of(x))); } catch (Throwable t) { s.append(t.getClass().getName()); } try { s.append(x.in()); } catch (Throwable t) { s.append(t.getClass().getName()); } for (Class<?> k : new Class<?>[] { Im.class, Ab.class, Kc.class }) { var ms = new TreeSet<String>(); for (var m : k.getDeclaredMethods()) ms.add(m.toString()); s.append(ms); } return s.toString().replaceAll("@[0-9a-f]+", ""); } }
