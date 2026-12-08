interface I {}
interface VI extends I {}
class C {}
value class VC<T extends VC> {
    void m(T t) {
        synchronized(t) {} // error
    }
}
