public class A {
    A(Object o) {}
    class N extends A { N(Object o) { super(o); } }
    class M extends N {
        M() { super(null); }
        M(Object o) { super(new M()); }
    }
}
