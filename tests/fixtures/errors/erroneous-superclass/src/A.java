import nope.Base;
class A extends NoSuch { A() { super(1); } void f() { super.g(); int x = super.h; } }
class B extends Base { B() { super(System.err); } }
