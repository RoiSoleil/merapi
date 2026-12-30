class T8012003b {
    interface SAM { void m(); }
    SAM s = () -> true ? "" : "";
    void test() {
        SAM a = () -> false ? "" : "";
    }
}
class BadSwitchExpressionLambda {
    interface SAM { void invoke(); }
    public static void m() {}
    public static void r(SAM sam) {}
    void test(int i) {
        SAM sam1 = () -> m();
        SAM sam2 = () -> switch (i) { case 0 -> m(); default -> m(); };
        r(() -> m());
        r(() -> switch (i) { case 0 -> m(); default -> m(); });
        return switch (i) { case 0 -> m(); default -> m(); };
    }
}
class VoidLambdaParameter {
    Runnable r = (void v) -> {};
    I i = (void v) -> {};
    interface I { void v(void v); }
}
class BadNestedLambda {
    void test() { Runnable add = (int x) -> (int y) -> x + y; }
}
class T8202372 {
    interface VoidFunc { void v(); }
    interface NonVoidFunc { String nv(); }
    interface ParamFunc { void p(); }
    void addVoid(VoidFunc v) {}
    void addNonVoid(NonVoidFunc nv) {}
    void addParam(ParamFunc p) {}
    void testVoid() {
        addVoid(() -> "");
        addVoid(() -> { return ""; });
        addVoid(() -> {});
        addVoid(() -> { return; });
    }
    void testNonVoid() {
        addNonVoid(() -> "");
        addNonVoid(() -> { return ""; });
        addNonVoid(() -> {});
        addNonVoid(() -> { return; });
    }
    void testParam() {
        addParam(() -> {});
        addParam((String x) -> {});
        addParam((String x1, String x2) -> {});
        addParam((int x) -> {});
    }
}
class BadExpressionLambda {
    interface SAM { void invoke(); }
    public static void m() {}
    void test() {
        SAM sam0 = () -> m();
        SAM sam1 = () -> true ? m() : m();
    }
}
