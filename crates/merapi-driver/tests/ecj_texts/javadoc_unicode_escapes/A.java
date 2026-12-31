class A {
    /** \u0009 @deprecated */
    static int i0009;
    /** \u000a @deprecated */
    static int i000a;
    /** \u000b @deprecated */
    static int i000b;
    /** \u000c @deprecated */
    static int i000c;
    /**
     * @\u0070\u0061\u0072\u0061\u006d str ok
     */
    void m(String str) {
    }
}
class X {
    int a = A.i0009;
    int b = A.i000a;
    int c = A.i000b;
    int d = A.i000c;
}
