import java.util.List;

class A {
    static void m(List<String>... a) {}

    void k(List<String>... a) {}
}

class B extends A {
    static void m(List<Integer>... b) {}

    void k(List<Integer>... b) {}
}

class C {
    static void v(int x, List<String>... a) {}
}

class D extends C {
    static void v(int x, List<Integer>[] b) {}
}
