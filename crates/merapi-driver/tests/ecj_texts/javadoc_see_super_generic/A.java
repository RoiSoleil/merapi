class A<T> {
    public void m(T t) {
    }
}
class B extends A<String> {
    /**
     * @see A#m(Object)
     */
    public void m(String s) {
    }
}
class C<T> {
    public void m(T t) {
    }
}
class D extends C<String> {
    /**
     * @see C#m(Nope)
     */
    public void m(String s) {
    }
}
class E<T> {
    E(T t) {
    }
}
class F extends E<String> {
    /**
     * @see E#E(Object)
     */
    F(String s) {
        super(s);
    }
}
