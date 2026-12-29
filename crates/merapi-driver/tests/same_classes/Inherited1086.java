import java.io.*; import java.lang.annotation.*; import java.util.*; import java.util.function.*;
class A { public String toString() { return "A"; } } class B extends A { public String toString() { return "B"; } } class D extends B implements Comparable<D> { public int compareTo(D d) { return 0; } public String toString() { return "D"; } } class E1 extends Exception { } class E2 extends E1 { } class E3 extends Exception { }
interface Ny { B cur(); B g(B a); }
interface Pq extends Ny { default B cur() { return null; } }
interface Cc { default B cur() { return null; } B g(B a); }
interface Aa<T> { default B cur() { return null; } B v(int... a); }
interface Xx { B cur(); }
abstract class Kc<T> implements Xx, Pq, Ny { public abstract D cur(); public D g(B a) { return null; } }
abstract class Ab extends Kc<B> implements Pq, Aa<B> { public abstract D cur(); }
class M { static String w(Object o) { return "O"; } static String w(A o) { return "A"; } static String w(B o) { return "B"; } static String w(D o) { return "D"; }
 static <X extends Ab & Xx & Cc> Object c0(X x) throws E1 { Object q = ((Supplier<Object>) () -> x.cur()).get(); return q; }
 public static String run() { return "k"; } }
