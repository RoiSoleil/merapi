import java.util.List;

class Main<C> {
    Object g = new C() {};
    Object h = new C();

    <X> void anonymous() {
        Object o = new X() {};
        o = new X(1) {};
        o = new X() { int q = zz; };
        new X() {}.toString();
    }

    <X> void plain() {
        Object o = new X();
        o = new X(zz);
        o = new X().toString();
    }

    <X extends List<String>> void bounded() {
        Object o = new X() {};
        o = new X();
    }
}
