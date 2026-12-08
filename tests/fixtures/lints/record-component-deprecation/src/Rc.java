class Rc {
    record A(G.Old a) {}
    record B(G.Old b) { void m(G.Old x) {} public G.Old b() { return null; } }
    record C(G.Old c) { C(G.Old c) { this.c = c; } void m(G.Old y) {} }
    record D(G.Old d, int i) { D(int i, G.Old d) { this(d, i); } }
}
