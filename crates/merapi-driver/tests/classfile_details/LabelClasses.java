import java.util.function.*;

class LabelClasses {
    enum C { A, B; C f; }

    int selector(Object c) {
        Object before = new Object() { };
        int r = switch (c) { case (new Object() { C z; }.z).A -> 1; default -> 3; };
        Object after = new Object() { };
        return r;
    }

    int plain(C c) {
        return switch (c) { case (new Object() { C z; }.z).A -> 1; default -> 3; };
    }

    int withNull(C c) {
        return switch (c) { case (new Object() { C z; }.z).A -> 1; case null, default -> 3; };
    }

    int inLambda(Object c) {
        return switch (c) {
            case (((Supplier<C>) () -> new C[] { new Object() { C z; }.z }[0]).get()).A -> 1;
            case (new Object() { Supplier<C> z = () -> C.A; }.z.get()).B -> 2;
            default -> 3;
        };
    }

    int dead(Object c) {
        if (false) {
            switch (c) {
                case (new Object() { C z; }.z).A: return 1;
                default:
            }
        }
        return 4;
    }
}
