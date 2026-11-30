class Base<X> {
}

class Outer<T> {
    class Inner {
    }

    class Mid extends Base<String> {
    }

    class Sub extends Mid {
        class D extends Base<Inner> {
            Inner field;
        }
    }

    class Sub2 extends Outer<String> {
        class E extends Base<Inner> {
            Inner field;
        }
    }
}
