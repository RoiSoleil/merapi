class MrefLookup2 {
    interface SAM1 { void m(int i); }
    interface SAM2 { void m(MrefLookup2 rec, int i); }
    static void static_m1(Integer i) {}
    static void static_m2(Integer a, Integer b) {}
    static void static_m3(String s) {}
    static void static_m4(String... ss) {}
    void m1(Integer i) {}
    void m2(Integer a, Integer b) {}
    void m3(String s) {}
    void m4(String... ss) {}
    static void testStatic() {
        SAM1 s1 = MrefLookup2::static_m1;
        SAM1 s2 = MrefLookup2::static_m2;
        SAM1 s3 = MrefLookup2::static_m3;
        SAM1 s4 = MrefLookup2::static_m4;
    }
    void testBadMember() {
        SAM1 s1 = MrefLookup2::m1;
        SAM1 s2 = MrefLookup2::m2;
        SAM1 s3 = MrefLookup2::m3;
        SAM1 s4 = MrefLookup2::m4;
    }
    void testMember() {
        SAM1 s1 = this::m1;
        SAM1 s2 = this::m2;
        SAM1 s3 = this::m3;
        SAM1 s4 = this::m4;
    }
    static void testUnbound() {
        SAM2 s1 = MrefLookup2::m1;
        SAM2 s2 = MrefLookup2::m2;
        SAM2 s3 = MrefLookup2::m3;
        SAM2 s4 = MrefLookup2::m4;
    }
}
class MrefLookup3 {
    interface A { void m(Integer i); }
    interface B { void m(String s); }
    interface C { Integer m(); }
    interface D { String m(); }
    static void bar(int x) {}
    int foo() { return 5; }
    static void make() {}
    void method() {
        A a = MrefLookup3::bar;
        B b = MrefLookup3::bar;
        C c = this::foo;
        D d = this::foo;
        a = MrefLookup3::make;
        c = MrefLookup3::make;
    }
}
