public class E {
    interface I {
        int C = 1;

        static int si() {
            return 2;
        }
    }

    static class Base {
        private static int secret = 3;

        private static int hidden() {
            return 4;
        }

        static int open() {
            return 5;
        }

        int inst() {
            return 6;
        }
    }

    static class G<T extends Base> {
        static int f() {
            return T.open();
        }

        int g() {
            return T.this.hashCode();
        }

        int h() {
            return T.super.hashCode();
        }
    }

    static <T extends I> int viaInterface() {
        return T.si();
    }

    static <T extends Base> int privates() {
        return T.secret + T.hidden();
    }

    static <T extends Base> int instance() {
        return T.inst();
    }

    static <T extends Base> int missing() {
        return T.nothing + T.none();
    }
}
