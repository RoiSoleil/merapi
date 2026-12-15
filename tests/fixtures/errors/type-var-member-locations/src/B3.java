interface I3 { static void sm() {} }
class B3 {
    void a(java.util.List<? extends I3> l) { l.get(0).sm(); }
    void b(java.util.List<? extends I3> l) { l.get(0).nope(); }
    <T extends Object & I3> void c(java.util.List<? extends T> l) { l.get(0).nope(); }
}
