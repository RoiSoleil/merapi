class Main {
    static boolean test(Object o) {
        return o != null;
    }

    static Object run() {
        boolean a = false && test(new Object() {
            class Member {}
        });
        boolean b = true || test(new Object() {});
        boolean c = false && test((Runnable) () -> {
            class Moved {}
            test(new Moved());
            test(new Object() {});
        });
        boolean d = true && test(new Object() {});
        boolean e = false || test(new Object() {});
        boolean f = false && a && test(new Object() {});
        boolean g = true || b || test(new Object() {});
        boolean h = (true ? false : a) && test(new Object() {});
        return new Object() {};
    }
}
