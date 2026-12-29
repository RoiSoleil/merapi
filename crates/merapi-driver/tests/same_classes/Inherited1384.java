import java.io.*; import java.lang.annotation.*; import java.util.*; import java.util.function.*;
class A { public String toString() { return "A"; } } class B extends A { public String toString() { return "B"; } } class D extends B implements Comparable<D> { public int compareTo(D d) { return 0; } public String toString() { return "D"; } } class E1 extends Exception { } class E2 extends E1 { } class E3 extends Exception { }
interface Aa { B cur(); B g(A a); }
interface Bz extends Aa { B cur(); }
interface Zz<T> { T cur(); }
interface Xx extends Zz<B>, Bz { default B cur() { return null; } }
interface Cc { B cur(); default B v(Integer a) { return null; } B g(B a); }
abstract class Kc implements Aa, Xx { public abstract D cur(); }
abstract class Ab implements Cc { public abstract D cur(); public abstract B v(int a); }
class M { static String w(Object o) { return "O"; } static String w(A o) { return "A"; } static String w(B o) { return "B"; } static String w(D o) { return "D"; }
 static <X extends Ab & Xx & Zz<B> & Aa> Object c0(X x) throws Exception { return "" + x.cur(); }
 public static String run() { return "k"; } }
