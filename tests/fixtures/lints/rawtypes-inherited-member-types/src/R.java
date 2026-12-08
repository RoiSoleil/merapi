class R<E> {
    class A<X> {
        class Xi {}
    }
    R r = new R() {
        A<String> a;
        A<String>.Xi b;
        A c;
    };
    class S extends R {
        A<String> a;
        A<String>.Xi b;
    }
    class T extends R<String> {
        A<String> a;
    }
}
