import java.util.function.IntSupplier;

public class Handles {
    private int f = 1;

    private int value() {
        return f;
    }

    private static int constant() {
        return 2;
    }

    interface I {
        private int p() {
            return 3;
        }

        default IntSupplier q() {
            return this::p;
        }

        default IntSupplier r() {
            return () -> p() + 1;
        }
    }

    class In {
        private int z() {
            return 4;
        }
    }

    IntSupplier a() {
        return this::value;
    }

    IntSupplier b() {
        return () -> f;
    }

    IntSupplier c(In i) {
        return i::z;
    }

    IntSupplier d() {
        return Handles::constant;
    }

    IntSupplier e() {
        return (IntSupplier & java.io.Serializable) () -> f;
    }
}
