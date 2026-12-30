class MrefLookup {
    void m1(String x) {}
    void m1(MrefLookup rec, String x) {}
    static void m2(String x) {}
    static void m2(MrefLookup rec, String x) {}
    static void m3(String x) {}
    void m3(MrefLookup rec, String x) {}
    void m4(String x) {}
    static void m4(MrefLookup rec, String x) {}
    interface SAM1 { void m(String x); }
    interface SAM2 { void m(MrefLookup rec, String x); }
    static void call1(SAM1 s) {}
    static void call2(SAM2 s) {}
    static void call3(SAM1 s) {}
    static void call3(SAM2 s) {}
    static void test1() {
        SAM1 s1 = MrefLookup::m1;
        call1(MrefLookup::m1);
        SAM1 s2 = MrefLookup::m2;
        call1(MrefLookup::m2);
        SAM1 s3 = MrefLookup::m3;
        call1(MrefLookup::m3);
        SAM1 s4 = MrefLookup::m4;
        call1(MrefLookup::m4);
    }
    static void test2() {
        SAM2 s1 = MrefLookup::m1;
        call2(MrefLookup::m1);
        SAM2 s2 = MrefLookup::m2;
        call2(MrefLookup::m2);
        SAM2 s3 = MrefLookup::m3;
        call2(MrefLookup::m3);
        SAM2 s4 = MrefLookup::m4;
        call2(MrefLookup::m4);
    }
    static void test3() {
        call3(MrefLookup::m1);
        call3(MrefLookup::m2);
        call3(MrefLookup::m3);
        call3(MrefLookup::m4);
    }
}
