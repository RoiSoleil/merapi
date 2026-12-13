public class IntersectionBoundIncompatibleReturn {
    static class Gen<E> {
        public E get(int i) {
            return null;
        }
    }

    static class Sub<E> extends Gen<E> {
        @Override
        public E get(int i) {
            return null;
        }
    }

    interface Bad<E> {
        Integer get(int i);
    }

    static class T {
        <U extends Sub<String> & Bad<String>> void m() {}
    }
}
