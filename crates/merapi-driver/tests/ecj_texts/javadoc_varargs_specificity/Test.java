class First {
    public void foo(Object... args) {
    }
    public void foo(String... args) {
    }
}
class Second {
    public void foo(String... args) {
    }
    public void foo(Object... args) {
    }
}
/**
 * @see First#foo(String)
 * @see Second#foo(String)
 * @see First#foo()
 * @see Second#foo()
 */
class X {
}
