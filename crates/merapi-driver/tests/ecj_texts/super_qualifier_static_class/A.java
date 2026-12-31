class B {
    static class S { S(int i) {} }
    class I extends S { I() { this.super(1); } }
    class J extends S { J(B b) { b.super(1); } }
    class K extends S { K(int x) { x.super(1); } }
    class L extends S { L() { B.this.super(1); } }
}
