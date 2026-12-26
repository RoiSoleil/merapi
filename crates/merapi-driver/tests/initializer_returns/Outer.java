package initializer_returns;

class S { void s(int i) { } }
class Out { class In { } }
class Kept0 extends S {
    static class N extends S {
        { s(1);
        }
    }
    Object p(Out o) {
        return
            o.new In() {
                { hashCode(); }
            };
    }
}
class Kept1 extends S {
    static class N extends S {
        { s(1);
        }
    }
    class I {
    }
    Object p(Out o) {
        return
            o.new In() {
                { hashCode(); }
            };
    }
}
class Kept2 extends S {
    static class N extends S {
        { s(1);
        }
    }
    class I {
        Object p(Out o) {
            return
                o.new In() {
                    { hashCode(); }
                };
        }
    }
}
class Kept3 extends S {
    static class N extends S {
        { s(1);
        }
    }
    class I {
        class J {
        }
        I() {
        }
        void m() { }
    }
}
class Kept4 extends S {
    static class N extends S {
        { s(1);
        }
    }
    Object p(Out o) {
        return
            o.new In();
    }
    class I {
    }
    Object q(Out o) {
        return
            o.new In(
            );
    }
}
