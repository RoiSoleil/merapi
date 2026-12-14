package p;
class Outer {
    interface A extends p.Outer.B {}
    interface B extends p.Outer.A {}
    class C implements Outer.B {}
    class D implements A, Outer.B {}
}
class E implements p.Outer.B {}
class F implements Outer.A, Outer.B {}
