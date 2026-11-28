public abstract class A {
    synchronized int f1;
    final volatile int f2 = 1;
    public private int f3;
    abstract int f4;
    private abstract void m1();
    abstract static void m2();
    abstract final void m3();
    public protected void m4() {
    }
    transient void m5() {
    }
    static A() {
    }
    native void m6() {
    }
    void m7();
    abstract void m8() {
    }
}

final interface I {
    private int X = 1;
    final void m();
    default static void d() {
    }
    static void s();
    default void e();
    protected void p();
}

private class B {
}

static class C {
}

abstract final class D {
}
