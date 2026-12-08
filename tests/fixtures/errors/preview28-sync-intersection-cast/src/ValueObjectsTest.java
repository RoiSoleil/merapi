interface I {}
interface VI extends I {}
class C {}
value class VC<T extends VC> {
    void foo(Object o) {
        synchronized ((VC & I)o) {} // error
    }
}
