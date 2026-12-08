class Main<T extends Base & Intf> {
    void foo() {
        T.Inner inner = null;
    }
}

class Base {
    static class Inner {}
}

interface Intf {
    class Inner {}
}
