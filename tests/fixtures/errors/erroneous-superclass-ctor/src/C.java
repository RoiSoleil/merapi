import java.util.List;

class C extends Nope {
    C() { super("x", null); }
    C(int a) { super(); }
}

class D extends List<String> {
    D() { super(1); }
}

class E extends p.Missing {
    E() { this(1); }
    E(int a) { super(a, a); }
}
