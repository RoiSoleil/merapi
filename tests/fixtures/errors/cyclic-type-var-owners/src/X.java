class X {
    <T extends U, U extends T> void m(int i) {}
    <T extends U, U extends T> X(T t) {}
    <T extends T> void n() {}
}
interface I<A extends B, B extends A> {}
record R<C extends D, D extends C>(int x) {}
class G<E extends F, F extends E> { <Q extends Q> G(int a, String... s) {} }
