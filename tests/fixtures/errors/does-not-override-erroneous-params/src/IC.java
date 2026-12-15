interface I1 { void m(Missing x); }
class C1 implements I1 { }
interface I2 { Missing2 m(); }
class C2 implements I2 { public Missing2 m() { return null; } }
class C3 implements I1 { public void m(Missing x) {} }
abstract class A4 { abstract void q(Missing3 z); }
class C4 extends A4 { }
interface I5 { void r(); }
class C5 implements I5, Missing5 { }
class C6 extends Missing6 implements I5 { }
