import java.io.*; import java.lang.annotation.*; import java.util.*; import java.util.function.*;
class A { public String toString() { return "A"; } } class B extends A { public String toString() { return "B"; } } class D extends B implements Comparable<D> { public int compareTo(D d) { return 0; } public String toString() { return "D"; } } class E1 extends Exception { } class E2 extends E1 { } class E3 extends Exception { }
interface Xx { B cur(); }
interface Cc { B cur(); default B v(int a) { return null; } }
interface Aa extends Cc, Xx { B cur(); }
interface Mm<T> extends Aa, Cc { T cur(); }
interface Bz extends Mm<B>, Aa { default B cur() { return null; } }
abstract class Kc implements Xx, Aa { public abstract D cur(); public abstract B v(int... a); }
abstract class Ab extends Kc implements Bz, Xx { }
class M { static String w(Object o) { return "O"; } static String w(A o) { return "A"; } static String w(B o) { return "B"; } static String w(D o) { return "D"; }
 static <X extends Ab & Xx & Mm<B>> Object c0(X x) throws E1 { Object q = ((Supplier<Object>) x::cur).get(); return q; }
 public static String run() { return "k"; } }
