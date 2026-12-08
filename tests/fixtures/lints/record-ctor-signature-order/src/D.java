class D {
    
    record R(Dep.Old o, Missing m) {
        R(Dep.Old o, Missing m) { this.o = o; this.m = m; }
    }
    record S<T>(Dep.Old o, T t) {
        <U> S(Dep.Old o, T t, U u) { this(o, t); }
        S(Dep.Old o, T t) { this.o = o; this.t = t; }
    }
}
