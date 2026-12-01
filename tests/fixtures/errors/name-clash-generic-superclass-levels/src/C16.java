class C8<T> {
    T with(T t) {
        return t;
    }
}

class C9 extends C8<Integer> {
    Integer with(Integer i) {
        return i;
    }
}

class C10 extends C9 {}

class C11 extends C10 {}

class C12 extends C11 {}

class C13 extends C12 {}

class C14 extends C13 {}

class C15 extends C14 {}

class C16<E> extends C15 {
    E with(E e) {
        return e;
    }
}
