class D {
    class C { Missing m; }
    record R(Missing m) {}
    record S(int i) { Missing q() { return null; } }
    enum E { A; Missing z; }
}
