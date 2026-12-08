public class Main {
    interface A {
        int value = 1;
    }

    interface B {
        int value = 2;
    }

    interface Both extends A, B {}

    static class Base {
        static final int value = 0;
    }

    static class Derived extends Base implements Both {}

    static class OnlyBase extends Base implements A {}

    int fromDerived = Derived.value;

    int fromOnlyBase = OnlyBase.value;
}
