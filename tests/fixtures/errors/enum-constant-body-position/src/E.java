enum E {
    A {
    },
    @Deprecated B {
        void g() {}
    };
    abstract void f();
}
abstract class X { abstract void h(); }
class Y { Object o = new X() { }; }
