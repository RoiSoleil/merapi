class A {
    void m(int[] a) throws Exception {
        final enum E { X }
        abstract enum F { X }
        final interface I { }
        abstract record R(int a) { }
        final abstract class C { }
        final record S(int a) { }
        abstract interface J { }
    }
}
