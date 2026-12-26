class O<A> {
    class I<B> {
        class D<T> { }
    }

    class J<B> extends I<B> { }
}

class Casts {
    Object inherited(O<String>.I<?>.D<String> v) {
        return (O<String>.J<?>.D<String>) v;
    }

    Object enclosing(O<?>.I<String> v) {
        return (O<?>.I<String>) v;
    }

    Object nested(O<String>.I<?>.D<String> v) {
        return (O<String>.I<?>.D<String>) v;
    }
}
