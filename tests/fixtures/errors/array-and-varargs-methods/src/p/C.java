package p;

import java.util.*;

class C {
    void q(String[] a) {}
    void q(String... a) {}
    void r(List<String>[] a) {}
    void r(List<Integer>... a) {}
    <T> void s(T... a) {}
    <T> void s(T[] a) {}
    C(int... a) {}
    C(int[] a) {}

    void use() {
        q("a", "b");
        q(new String[0]);
        new C(1, 2);
    }

    static class In {
        void q(Object[] a) {}
        void q(Object... a) {}
    }

    void local() {
        class L {
            void q(int[] a) {}
            void q(int... a) {}
        }
    }
}
