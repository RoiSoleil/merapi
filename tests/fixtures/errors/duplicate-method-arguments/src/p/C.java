package p;

import java.util.*;

class C {
    <T> void p(List<T> t) {}
    <U> void p(List<U> t) {}
    void v(String... a) {}
    void v(String... b) {}
    C(int a) {}
    C(int b) {}
    int body(int a) { return a; }
    int body(int b) { int x = "s"; }
    <T extends Number> T gen(T a) { return a; }
    <T extends Number> T gen(T b) { String s = b; return b; }
    void thrown(int a) {}
    void thrown(int b) throws String {}

    enum E {
        A;
        void m(int a) {}
        void m(int b) {}
    }

    record R(int x) {
        void m(int a) {}
        void m(int b) {}
    }

    @interface An {
        int m();
        int m();
    }

    interface I {
        void m(int a);
        void m(int b);
    }

    static class In {
        In(String a) {}
        In(String b) {}
    }

    void local() {
        class Lo {
            void m(int a) {}
            void m(int b) {}
        }
        Object o = new Object() {
            void m(int a) {}
            void m(int b) {}
        };
    }
}
