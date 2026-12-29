class C<T> { static T VALUE = null; Zork z; }
class X {
    void a(C<Integer> c) {
        Object o = c.VALUE;
        Object p = c.z;
        Object q = C.VALUE;
    }
}
class W extends C<String> {
    Object o = z;
    { VALUE = null; }
}
