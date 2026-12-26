interface C<T> {
    class K extends D implements C {
    }
}

class D {
    class I<U extends D.I> extends C.K {
    }
}
