class A {
    record B(int a) { native void m(); static native void n(); }
    record C(int a) { static C { } }
    record D(int a) { final D { } }
    record E(int a) { synchronized E { } }
    record F(int a) { public private F { } }
    record G(int a) { public G { } }
}
