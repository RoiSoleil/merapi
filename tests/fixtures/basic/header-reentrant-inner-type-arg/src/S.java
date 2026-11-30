interface Box<X> {}

class S<T> implements Box<S<T>.I> {
  class I {
    T f;
  }
}

class N<T extends Number> implements Box<N<T>.E> {
  class E {
    T v;

    T get() {
      return v;
    }
  }
}
