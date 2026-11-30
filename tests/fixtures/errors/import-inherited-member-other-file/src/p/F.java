package p;

import p.F.Nested;

public class F extends Base {
    public static Nested make() {
        return new Nested();
    }
}
