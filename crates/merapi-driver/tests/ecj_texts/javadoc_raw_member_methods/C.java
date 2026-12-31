package q;
class Test<T> {
    /**
     * @see Sub#add(T)
     * @see Sub#Sub(T)
     */
    Test(T t) {
    }
    public boolean add(T t) {
        return true;
    }
}
class Sub<E extends Number> extends Test<E> {
    Sub(E e) {
        super(null);
    }
    public boolean add(E e) {
        return true;
    }
}
