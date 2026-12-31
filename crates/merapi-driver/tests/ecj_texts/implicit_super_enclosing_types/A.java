class Outer { class Inner {} }
class Top extends Outer.Inner {}
class Static { static class Nested extends Outer.Inner {} }
class Member { class M extends Outer.Inner {} }
class Local {
    void f() { class L extends Outer.Inner {} }
    static void g() { class S extends Outer.Inner {} }
}
