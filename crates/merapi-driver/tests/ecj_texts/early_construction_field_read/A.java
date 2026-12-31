class P {
    P(int i) {}
    P(int a, Object b) {}
    P(Object o) {}
}
class T extends P {
    int x;
    T() { super(this.x); }
}
class U {
    int x;
    U(int i) {}
    U(Object o) {}
    U() { this(this.x); }
}
class V extends P {
    int x;
    int m() { return 1; }
    V() { super(this.m(), this.x); }
}
class W extends P {
    W() { super(this); }
}
