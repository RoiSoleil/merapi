class G {
    @Deprecated static class Old {}
}
class H {
    record R(G.Old x, int y) {
        void m(G.Old p) {}
        R { }
        public G.Old x() { return null; }
    }
    record S(G.Old x) {
        S(G.Old x) { this.x = x; }
    }
}
