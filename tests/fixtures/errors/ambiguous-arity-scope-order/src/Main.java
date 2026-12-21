interface I { void m(); <T> void m(T a, String b); Object m(String a, Object b); }
interface J extends I { String m(String a, Object b); void m(); }
interface C extends I, J {}
class Main { void t(C c) { c.m("a", "b"); } }
