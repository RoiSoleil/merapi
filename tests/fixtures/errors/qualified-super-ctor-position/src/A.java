class QualifiedSuperCtor<X> {
    class U<Y> extends QualifiedSuperCtor<X> {
        <B> U(B b) {
            <Object>super();
        }

        U(int i) {
            <Object>this("");
        }
    }

    class V<Z> extends U<Z> {
        <C> V(QualifiedSuperCtor<X> t) {
            t.<Integer>super("");
        }
    }

    <A> QualifiedSuperCtor() {
    }
}
