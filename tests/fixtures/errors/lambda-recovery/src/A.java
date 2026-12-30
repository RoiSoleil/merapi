class BadRecovery {
    interface SAM1 { void m(Object o); }
    void m(SAM1 m) {}
    void test() { m((receiver, t) -> { receiver.someMemberOfReceiver(() -> { Object x = f; }); }); }
}
class TargetType43 {
    void m(Object o) {}
    void test(Object obj) {
        Object o = x -> { new NonExistentClass(x); return 5; };
        m(x -> { new NonExistentClass(x); return 5; });
    }
}
class LambdaRecovery {
    interface I { int convert(int i); }
    interface O { Object convert(Object o); }
    void t1(I f, String e) {
        t1(param -> param);
        t1(param -> voidMethod(param));
    }
    void t2(O f, String e) {
        t2(param -> param);
        t2(param -> voidMethod(param));
    }
    void voidMethod(Object o) {}
}
