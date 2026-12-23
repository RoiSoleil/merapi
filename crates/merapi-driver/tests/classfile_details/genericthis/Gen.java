package genericthis;

import java.util.*;
class Gen<K, V extends Comparable<V>> {
    class In<T> { void m(T t) {} class Deep { } }
    class Plain { int f; }
    static class St { class X { } }
    static class Sg<T> { class X { } }
    Object a() {
        class Loc<Q> { Q q; class LocIn { } }
        Object an = new Object() { class M { } class N<T> { } };
        class Loc2 { }
        return new Object() { Object b() { return new Comparator<K>() { public int compare(K x, K y) { return 0; } }; } };
    }
    static Object s() {
        class Loc { }
        return new Object() { };
    }
    static <T> Object g() {
        class Loc { T t; }
        return new Object() { T t; };
    }
    interface I<T> { default void d() { } }
    enum E { A { } }
}
