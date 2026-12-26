class A {
 interface I { }
 interface J { /** x */ }
 interface K extends I {

 }
 class L { }
 enum M { }
 enum M2 { ; }
 enum M3 { A { } }
 @interface N { }
 void f() { }
 { }
 static { }
 record R() { }
 record R2(int a) { R2 { } void g() { } }
 A() { }
 A(int i) { }
 A(long i) { super(); }
 Object o = new Object() { };
 Runnable r = () -> { };
 void g(int k) { try { } catch (RuntimeException e) { } finally { } for (;;) { } }
 void h(int k) { switch (k) { } synchronized (this) { } if (k == 1) { } else { } while (k > 2) { } { } class Z { } return; }
 void i(int k) { { // c
 } if (k > 1) { /* a */ } ; do { } while (k == 3); switch (k) { case 1: { } default: } }
}
class B {
 enum M3 { A { } }
 enum M4 { A }
 enum M5 { A { }, B { }; }
}
