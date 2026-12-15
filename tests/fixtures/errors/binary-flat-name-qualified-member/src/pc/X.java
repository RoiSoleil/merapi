package pc;
class S {
    static class In { static void m() {} }
    void f() { class Loc { } }
}
class X {
    void m() {
        pc.L$In.m();
        int i = pc.L$In.F;
        Object c = pc.L$In.class;
        pc.L$Pkg.m();
        pc.L$Priv.m();
        pc.S$In.m();
        Object d = pc.S$1Loc.class;
        java.util.Map$Entry.comparingByKey();
    }
}
