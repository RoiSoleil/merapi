class A<T> {
    class Inner { }

    class Sub<X extends Inner> extends A implements Comparable<Inner> {
        Inner field;

        public int compareTo(Inner i) { return 0; }
    }

    static class Nested extends A { Inner field; }

    Object m() {
        class Local extends A implements Comparable<Inner> {
            public int compareTo(Inner i) { return 0; }
        }
        return new Local();
    }
}

class B extends A { Inner field; }
