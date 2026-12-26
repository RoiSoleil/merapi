class A {
    enum E { X { void f() { } }, Y, Z(1); E(int... a) { } abstract void f(); }
    enum F implements Runnable { X { public void run() { } }, Y }
    enum G { X { void f() { } }, Y; void f() { } }
}
