class Main<U> { public static void main(String[] args) { System.out.println("ok"); }
    class Foo<V> { Foo(V x) { } <Z> Foo(V x, Z z) { } <Z extends Number> Foo(Z z, V x, int k) { } }
    static class Bar<V> { <Z> Bar(V v, Z z) { } <Z extends Comparable<Z>> Bar(Z z) { } }
    static class Baz { <Z> Baz(Z z) { } <Z extends CharSequence> Baz(Z z, Z[] y, int... k) { } }
    void m() {
        new Foo<>(1, "") { }; new Foo<Integer>(1, "") { }; new Foo<>(2, "a", 3) { };
        new Bar<>("a", 1) { }; new Bar<String>("a", 1) { }; new Bar<>("z") { }; new Bar<String>("z") { };
        new Baz("a") { }; new Baz("a", new String[0], 1, 2) { }; new <String>Baz("a") { }; new <String>Bar<Integer>(1, "a") { };
    }
}
class G6 { static class Q<V> { V v; <Z> Q(V v, Z z) { this.v = v; } <Z> Q(java.util.List<Z> l, Z[] a, V... v) { } }
  static Object o(int k) { String s = "x"; return new Q<>(1, 2) { public String toString() { return s + v + k; } }; }
  static void show() { System.out.println(o(3)); System.out.println(new Q<>(java.util.List.of("a"), new String[0], 1, 2) { }.v); } }
