class FI {
    static final class F { void f() {} }
    static class G extends F {
        void g() { f(); }
    }
    sealed interface S permits T {}
    static final class T implements S {}
    static class U extends T {}
}
