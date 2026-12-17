package misc;

class ConstField {
    static final int shared = 11;
    static final int folded = Helper.VALUE;
    final int value = 7;
    final boolean flag = false;
    static int calls;

    static class Helper {
        static final int VALUE = 42;
    }

    static ConstField next(ConstField receiver) {
        calls++;
        return receiver;
    }

    int sum() {
        return this.value + this.shared;
    }

    int bare() {
        return value;
    }

    int explicitThis() {
        return this.value;
    }

    int bareStatic() {
        return shared;
    }

    int explicitStatic() {
        return this.shared;
    }

    int qualified(ConstField other) {
        return next(other).value + next(null).shared + other.value;
    }

    boolean foldedCondition() {
        if (this.flag) {
            return true;
        }
        return this.staticCondition();
    }

    boolean staticCondition() {
        return this.flag || this.shared == 11;
    }

    boolean compare(ConstField other) {
        return other.value == this.value;
    }

    int foldedStatic() {
        return folded + Helper.VALUE;
    }
}
