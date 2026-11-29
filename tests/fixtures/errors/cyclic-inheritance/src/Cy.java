class A extends A {}
class B extends B.Missing {}
class C extends D {} class D extends C {}
interface I extends J {} interface J extends I {}
interface K extends K {}
class O { class In extends In.X {} }
class P extends P.Q { static class Q {} }
class R implements R.S { interface S {} }
class T<X extends T.U> { static class U {} }
class V { static class W extends V {} }
class E1 extends E2.F {} class E2 extends E1 { static class F {} }
