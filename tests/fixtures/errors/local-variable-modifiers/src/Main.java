class Main {
void m1() { final synchronized String s; }
void m2() { final static int s = 1; }
void m3() { @Deprecated private int s = 1; }
void m4() { final transient volatile int a, b; }
void m13() { final abstract int s = 1; }
void m14() { final native int s = 1; }
void m30() { final static class A { } strictfp class B { } final private class C { } abstract static class D { } final strictfp class E { } final synchronized class F { } }
}
