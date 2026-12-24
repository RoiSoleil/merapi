import java.util.List;

class Main {
    class Inner {}
    interface Shape<T> { void draw(T t); }
    static abstract class Base<T> {
        Base(T t) {}
        abstract void run(T t);
    }

    Main main;
    int i;
    static Object field = new Missing() { int q = a; void f() { i++; } };

    void names() {
        Object o = new Missing() { int q = a; void f() { b(); } };
        o = new Missing() { int q = ""; };
        o = new Missing() { void f() { super.g(); this.h(); c.d(); } };
        o = new Missing() { @Override public void f() {} };
        o = new Missing() { Unknown u; Unknown m(Unknown p) { return null; } };
        o = new Missing<Unknown>() { int q = a; };
        o = new Missing<>() { int q = a; };
        o = new Missing() { Object p = new Unknown() { int q = a; }; };
        o = new Missing() { { int q = a; } static int w = a; };
        o = new java.util.Missing() { int q = a; };
        o = new missing.Missing() { int q = a; };
        Runnable r = () -> new Missing() { int q = a; };
    }

    void qualified() {
        Object o = main.new Missing() { int q = a; };
        o = unknown.new Inner() { int q = a; };
        o = (null).new Inner() { int q = a; };
        o = i.new Inner() { int q = a; };
    }

    void supertypes() {
        Object o = new String("") { int q = a; };
        o = new Shape<String>(1) { int q = a; public void draw(String s) {} };
        o = new Shape<>(1) { int q = a; public void draw(Object s) {} };
        o = new Base<String>() { int q = a; void run(String s) {} };
        o = new Base<String>(b) { int q = a; void run(String s) {} };
        o = new Base<>() { int q = a; void run(String s) {} };
        o = new Missing() { void f() { hashCode(1); wait(1L, "", 2); } };
    }
}
