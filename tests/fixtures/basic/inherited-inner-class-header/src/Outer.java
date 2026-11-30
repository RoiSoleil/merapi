class Outer<T> {
    class Inner {
    }

    class Sub extends Outer<String> {
        Inner f;
    }

    class Sub2 extends Outer<Integer> implements Comparable<Inner> {
        Inner g;

        public int compareTo(Outer<T>.Inner o) {
            return 0;
        }
    }
}
