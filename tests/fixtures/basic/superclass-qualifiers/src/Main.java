import java.util.*; import p.Outer.Inner; import p.Outer.Gen; import p.Outer;

class Main<T> { public static void main(String[] args) { new A1(new Outer<>()); new A3(new Outer<>()); System.out.println("ok"); } class Inner { Inner() { } } class Deep { class D2 { } } }
class R1 extends Main.Inner { R1(Main<String> f) { f.super(); } R1(Main f, int a) { f.super(); } }
class R2 extends Main<String>.Inner { R2(Main<String> f) { f.super(); } <Q extends Main<String>> R2(Q q, long b) { q.super(); } R2(List<? extends Main<String>> l) { l.get(0).super(); } }
class R3<X> extends Main<X>.Inner { R3(Main<X> f) { f.super(); } }
class R4 extends Main<String>.Deep.D2 { R4(Main<String>.Deep d) { d.super(); } }
class R5 extends Main<String> { class Z extends Inner { Z(R5 r) { r.super(); } Z(Main<String> r) { r.super(); } Z() { new R5().super(); } } }
class R6 { class I { } static class J extends I { J(R6 r) { (r).super(); } J(boolean b, R6 x) { (b ? x : null).super(); } J(K k) { k.super(); } } }
class K extends R6 { class L extends I { L() { K.this.super(); } } }
class A1 extends Inner { A1(Outer<String> m) { m.super(); } }
class A2 extends Outer.Inner { A2(Outer<String> m) { m.super(); } }
class A3 extends Outer<String>.Inner { A3(Outer<String> m) { m.super(); } }
class A5<K> { class In<Z> { } class S extends In { S(A5<?> q) { q.super(); } } }
class A6<Q> { static class W extends Outer<String> { class S extends Inner { S(Outer<String> m) { m.super(); } S(W w) { w.super(); } } } }
