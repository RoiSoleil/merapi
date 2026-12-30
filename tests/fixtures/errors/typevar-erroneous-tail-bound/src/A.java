class ErroneousTailBound<X extends Number & MissingInterface> {
    <X> ErroneousTailBound<X> m() {
        return null;
    }

    <X extends Number & MissingInterface> ErroneousTailBound<X> m(X x) {
        return null;
    }

    ErroneousTailBound<?> f1 = m();
    ErroneousTailBound<?> f2 = m("");
}
