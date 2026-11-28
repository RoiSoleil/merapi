public class Q {
    private int f;
    private int g() { return f; }
    static class S extends Q { }
    int m(S s) { return s.f; }
    int n(S s) { return s.g(); }
    int o(Q q) { return q.f + q.g(); }
}
