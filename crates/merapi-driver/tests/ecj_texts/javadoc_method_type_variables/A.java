class A {
    /**
     * @see A#foo(int,int)
     */
    <U> void foo(U u) {
    }
}
class G<T> {
    /**
     * @see G#foo(int,int)
     */
    <U> void foo(U u) {
    }
}
class Outer<T> {
    class Inner {
        /**
         * @see Outer.Inner#foo(int,int)
         */
        <U> void foo(U u) {
        }
    }
}
