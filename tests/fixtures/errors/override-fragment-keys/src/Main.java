class Base1 {
    void take(Object[] args) {}
}

class VarargsOverride extends Base1 {
    void take(Object... args) {}
}

class Base2 {
    void take(Object... args) {}
}

class ArrayOverride extends Base2 {
    void take(Object[] args) {}
}

class UncheckedBox {
    static class Box<T> {}
    static class Parent {
        Box<Integer> value() { return null; }
    }
    static class Child extends Parent {
        Box value() { return null; }
    }
}
