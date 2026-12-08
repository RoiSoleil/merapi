import java.util.List;

class Rq {
    record E(List<G.Old> l, int i) {
        E(java.util.List<G.Old> l, int i) { this.l = l; this.i = i; }
        void m(G.Old x) {}
    }
    record F(G.Old o) {
        F(Object o, G.Old p) { this(p); }
    }
}
