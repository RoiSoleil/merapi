public class Main {
    interface Base {
        int CONSTANT = 1;
        String NAME = "base";

        default int value() {
            return CONSTANT;
        }
    }

    interface Derived extends Base {}

    class Impl implements Derived {
        int a = Derived.super.CONSTANT;
        int b = Derived.super.NAME.length();
        int c = Derived.super.value();

        Runnable r() {
            return Derived.super::value;
        }
    }
}
