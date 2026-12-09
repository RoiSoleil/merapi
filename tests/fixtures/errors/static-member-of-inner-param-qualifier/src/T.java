class Sup2<T> {
    class I {
        class J { }
        static class K { }
    }
    static class St {
        class In { }
    }
}

class T {
    Sup2<String>.I.J a;
    Sup2<String>.I.K b;
    Sup2<String>.St.In c;
    void m() {
        Sup2<String>.I.J e = null;
        Sup2<String>.I.K f = null;
    }
}
