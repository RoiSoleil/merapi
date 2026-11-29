package p;
public class A extends q.B { void m() { toString(); hashCode(); } }
class T1 extends T2 {} class T2 extends T3 {} class T3 extends T1 {}
class X extends Y.Z {} class Y { static class Z extends X {} }
class G extends G2<G> {} class G2<T> {}
interface I1 extends I2 {} interface I2 extends I3, Runnable {} interface I3 extends I1 {}
class Imp implements I1 { public void run() {} }
class L { void m() { class Loc extends Loc {} } }
class Arr extends java.util.ArrayList<Arr> {}
