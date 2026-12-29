import java.io.*; import java.lang.annotation.*; import java.util.*; import java.util.function.*;
class A { public String toString() { return "A"; } } class B extends A { public String toString() { return "B"; } } class D extends B implements Comparable<D> { public int compareTo(D d) { return 0; } public String toString() { return "D"; } } class E1 extends Exception { } class E2 extends E1 { } class E3 extends Exception { }
interface Bz { B cur(); }
interface Zz { B cur(); B g(B a); }
interface Mm extends Zz, Bz { B cur(); B v(int a); }
interface Aa extends Bz { default B v(int... a) { return null; } B g(B a); }
interface Pq<T> { T cur(); }
abstract class Kc implements Bz, Pq<B>, Mm { public abstract B v(int a); public abstract B g(B a); }
abstract class Ab extends Kc implements Zz, Pq<B> { public abstract B v(Integer a); }
class M { static String w(Object o) { return "O"; } static String w(A o) { return "A"; } static String w(B o) { return "B"; } static String w(D o) { return "D"; }
 static Object c0(Ab x) { Object q = x.cur(); return q; }
 public static String run() { return "k"; } }
