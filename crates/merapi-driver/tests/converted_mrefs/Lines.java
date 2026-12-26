package converted_mrefs;

interface Fv { Object go(Object a); }
class Lines {
    Object a(Lines t) {
        return (Fv)
            t::join;
    }
    Fv b(Lines t) {
        return
            t::join;
    }
    Object join(Object... a) { return a; }
    static String format(Object... a) { return ""; }
    Object d() {
        return (Fv)
            Lines
                ::format;
    }
    Object e() {
        return
            (Fv)
            x ->
                x;
    }
    Object f() {
        return
            (Fv)
            x -> {
                return x; };
    }
    void g() {
        Object o = (Fv)
            Lines
                ::format;
        Fv p =
            Lines
                ::format;
    }
}
