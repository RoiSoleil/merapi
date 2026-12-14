package p;

import java.util.*;

class C {
    void clash(List<String> a) {}
    void clash(List<Integer> a) { int x = "s"; }
    void m(List<String> a) {}
    void m(List<Integer> a) {}
    void m(List<Double> a) {}
    void m(List<Integer> b) {}
    <T> void g(T t) {}
    void g(Object o) {}
    <T extends Number> void n(List<T> t) {}
    <T> void n(List<T> t) {}
    void v(Set<String>... a) {}
    void v(Set<Integer>... a) {}
    C(List<String> a) {}
    C(List<Integer> a) {}

    void use() {
        clash(new ArrayList<String>());
        clash(new ArrayList<Integer>());
        clash((List) null);
        new C(new ArrayList<Integer>());
    }

    void local() {
        class L {
            void m(List<String> a) {}
            void m(List<Integer> a) {}
        }
        Object o = new Object() {
            void m(List<String> a) {}
            void m(List<Integer> a) {}
        };
    }

    static class In {
        void m(Map<String, Integer> a) {}
        void m(Map<Integer, String> a) {}
    }
}

class D extends C {
    D() { super(null); }
    void clash(List<Integer> a) {}
}

class E extends C {
    E() { super(null); }
    void clash(List<Double> a) {}
}

interface I {
    void m(List<String> a);
    void m(List<Integer> a);
}

enum En {
    A;
    void m(Map<String, Integer> a) {}
    void m(Map<Integer, String> a) {}
}

record R(int x) {
    void m(Set<String> a) {}
    void m(Set<Integer> a) {}
}
