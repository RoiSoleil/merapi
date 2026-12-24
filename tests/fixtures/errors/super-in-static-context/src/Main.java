class P { void p() {} int f; }
class Main extends P {
    static void a() {
        super.p();
        super.q();
        int j = super.g;
        int u = super.toString();
        super.p(1);
        super.p(undefined);
    }
    interface J {
        default void a() {
            super.p();
            super.q();
            int i = super.f;
            String t = super.f;
        }
        interface K { default void b() { super.p(undefined); } }
    }
}
interface T { default void a() { super.x(undefined); } }
class E extends Missing { static void a() { super.q(); } }
