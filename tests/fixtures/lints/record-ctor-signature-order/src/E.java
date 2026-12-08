class E {
    record P(Dep.Old o) {
        P(Dep.Old o, int x) { this(o); }
        P(Dep.Old o) { this.o = o; }
    }
    record Q(Dep.Old o) {
        Q(Dep.Old o, int x) { this(o); }
        Q { }
    }
    record T(Dep.Old o) {
        void m(Dep.Old z) {}
        T(Dep.Old o) { this.o = o; }
    }
}
