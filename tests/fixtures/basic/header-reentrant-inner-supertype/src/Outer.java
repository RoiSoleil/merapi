class Base<X> {}

class Outer<T> {
    class Inner extends Base<Outer<T>.Inner> {}
}
